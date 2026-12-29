//! The two stores of Linux as they are (see [`super::stores`]): the keyring of the kernel, and the
//! Secret Service of the desktop over D-Bus.

use std::collections::HashMap;
use std::io;
use std::time::Duration;

use secret_service::{Collection, EncryptionType, Error, SearchItemsResult, SecretService};

use super::calls::{Calls, Within};
use super::stores::{Desktop, Kernel, Said, Stores, Wait, not_now};
use super::{STORE_SERVICE, system};
use crate::paths::StatePaths;

/// How long the desktop has for its answer.
const ANSWERS: Duration = Duration::from_secs(5);
/// How long a person has to unlock their keyring. Surfaces wait 40 seconds for a login.
const UNLOCKS: Duration = Duration::from_secs(25);

/// The names of what the desktop was given.
const NOTES: &str = "in-keyring.json";

static CALLS: Calls = Calls::new(Duration::from_secs(10));

struct InKernel;
struct OnDesktop;

/// Does `work` with the stores of this computer.
pub(super) fn with<T>(work: impl FnOnce(&Stores<'_>) -> io::Result<T>) -> io::Result<T> {
    let stores = Stores {
        kernel: &InKernel,
        desktop: &OnDesktop,
        notes: StatePaths::resolve()?.root.join(NOTES),
    };
    work(&stores)
}

pub(super) fn read(entry: &str, wait: Wait) -> io::Result<Option<String>> {
    with(|stores| stores.read(entry, wait))
}

pub(super) fn write(entry: &str, value: &str) -> io::Result<()> {
    with(|stores| stores.write(entry, value))
}

pub(super) fn delete(entry: &str) -> io::Result<()> {
    with(|stores| stores.delete(entry))
}

impl Kernel for InKernel {
    fn read(&self, entry: &str) -> io::Result<Option<String>> {
        system::read(entry, Wait::No)
    }

    fn write(&self, entry: &str, value: &str) -> io::Result<()> {
        system::write(entry, value)
    }

    fn delete(&self, entry: &str) -> io::Result<()> {
        system::delete(entry)
    }
}

impl Desktop for OnDesktop {
    fn read(&self, entry: &str, wait: Wait) -> Said {
        let name = entry.to_owned();
        let read = ask(wait, move || async move {
            let service = connect().await?;
            let mut found = search(&service, &name).await?;
            if wait == Wait::ForPerson && !is_open(&service, &found).await? {
                match found.locked.first() {
                    Some(item) => item.unlock().await?,
                    None => service.get_default_collection().await?.unlock().await?,
                }
                found = search(&service, &name).await?;
            }
            if !is_open(&service, &found).await? {
                return Ok(Said::Nothing);
            }
            match &found.unlocked[..] {
                [] => Ok(Said::NotHere),
                [item] => {
                    let value = String::from_utf8(item.get_secret().await?);
                    Ok(value.map_or(Said::Nothing, Said::Here))
                }
                // Nobody can say which of them counts.
                _ => Ok(Said::Nothing),
            }
        });
        read.unwrap_or(Said::Nothing)
    }

    fn write(&self, entry: &str, value: &str, wait: Wait) -> io::Result<()> {
        let (name, value) = (entry.to_owned(), value.to_owned());
        let written = ask(wait, move || async move {
            let service = connect().await?;
            let keyring = service.get_default_collection().await?;
            if keyring.is_locked().await? {
                match wait {
                    Wait::ForPerson => keyring.unlock().await?,
                    Wait::No | Wait::Briefly => return Ok(false),
                }
            }
            let label = format!("Weavr {name}");
            let value = value.as_bytes();
            keyring
                .create_item(&label, named(&name), value, true, "text/plain")
                .await?;
            Ok(true)
        });
        written?.then_some(()).ok_or_else(not_now)
    }

    fn delete(&self, entry: &str) -> io::Result<()> {
        let name = entry.to_owned();
        let deleted = ask(Wait::Briefly, move || async move {
            let service = connect().await?;
            let found = search(&service, &name).await?;
            for item in &found.unlocked {
                item.delete().await?;
            }
            is_open(&service, &found).await
        });
        deleted?.then_some(()).ok_or_else(not_now)
    }
}

/// One call to the desktop. A thread that also serves others hands them on first.
fn ask<T: Send + 'static, F: Future<Output = Result<T, Error>>>(
    wait: Wait,
    work: impl FnOnce() -> F + Send + 'static,
) -> io::Result<T> {
    use tokio::runtime::{Handle, RuntimeFlavor};
    let within = match wait {
        Wait::ForPerson => Within::Person(UNLOCKS),
        Wait::No | Wait::Briefly => Within::Answer(ANSWERS),
    };
    let make = || CALLS.make(within, work);
    let answer = match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(make),
        _ => make(),
    };
    answer?.map_err(io::Error::other)
}

async fn connect() -> Result<SecretService<'static>, Error> {
    SecretService::connect(EncryptionType::Dh).await
}

/// What tells an entry of ours from all others.
fn named(entry: &str) -> HashMap<&str, &str> {
    HashMap::from([("service", STORE_SERVICE), ("username", entry)])
}

type Found<'a> = SearchItemsResult<secret_service::Item<'a>>;

async fn search<'a>(service: &'a SecretService<'_>, entry: &str) -> Result<Found<'a>, Error> {
    service.search_items(named(entry)).await
}

/// Whether what was found is all there is. A keyring that is locked may keep to itself what it has.
async fn is_open(service: &SecretService<'_>, found: &Found<'_>) -> Result<bool, Error> {
    if !found.locked.is_empty() {
        return Ok(false);
    }
    if !found.unlocked.is_empty() {
        return Ok(true);
    }
    let keyring: Collection<'_> = service.get_default_collection().await?;
    Ok(!keyring.is_locked().await?)
}

#[cfg(test)]
mod tests;
