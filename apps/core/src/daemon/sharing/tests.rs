//! From the owner's yes to every end of it, in the service's own handler; without a relay.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use weavr_policy::{ApprovalMode, Capability, Length};
use weavr_session::{CommandSpec, RandomIds, SessionRegistry, Store, SystemClock, TermSize};

use super::*;
use crate::ipc::ShareWhat;
use crate::remote_access::access::tests::account;

struct Service {
    handler: Arc<DaemonHandler>,
    _dir: tempfile::TempDir,
}

impl Drop for Service {
    fn drop(&mut self) {
        for s in self.handler.registry.list() {
            let _ = self.handler.registry.terminate(&s.id);
        }
    }
}

impl Service {
    fn terminal(&self) -> String {
        let spec = CommandSpec {
            program: None,
            args: Vec::new(),
            cwd: std::env::temp_dir(),
        };
        let size = TermSize { cols: 80, rows: 24 };
        match self.handler.start_session(None, spec, size) {
            Response::Session { session } => session.id,
            other => panic!("{other:?}"),
        }
    }
}

/// The service's own handler on a computer that is logged in.
fn service() -> Service {
    let dir = tempfile::tempdir().unwrap();
    let paths = crate::paths::StatePaths::at(dir.path());
    crate::credentials::save(&paths, &account()).unwrap();
    let runtime = tokio::runtime::Handle::current();
    let link = crate::link::Link::start(paths.clone(), runtime.clone());
    let registry = SessionRegistry::new(
        Store::open_in_memory().unwrap(),
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        "test".into(),
    );
    let handler = DaemonHandler::new(&paths, registry, Arc::default(), &Arc::new(link), runtime);
    Service { handler, _dir: dir }
}

fn wants(scope: Scope, capabilities: &[Capability]) -> NewGrant {
    NewGrant {
        grantee: Some("deniz".into()),
        scope,
        workspace: None,
        alias: "frontend".into(),
        capabilities: capabilities.to_vec(),
        length: Length::Secs(3600),
        mode: ApprovalMode::Manual,
        team: None,
    }
}

fn code_of(reply: &Response) -> &str {
    match reply {
        Response::Error { code } => code,
        other => panic!("{other:?}"),
    }
}

const NAMED: &str = "ses_0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d";

fn asked_nobody(_: &NewGrant) -> Result<Made, Response> {
    panic!("the relay is asked")
}

/// AC-8, AC-12: a request of a person for a live terminal is looked at here first. Without an
/// account nobody else can be asked, which would be the answer otherwise.
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_a_request_for_a_live_terminal_is_refused_before_the_relay_is_asked() {
    let service = service();
    let session = service.terminal();
    std::fs::remove_file(crate::account::account_file(&service.handler.paths)).unwrap();
    let ask = |capability| Request::Grant {
        grantee: Some("deniz".into()),
        what: ShareWhat::Session(session.clone()),
        capabilities: vec![capability],
        duration_secs: Some(3601),
        mode: ApprovalMode::Manual,
        team: None,
    };
    let why = |open| match open {
        true => "server:invalid_duration",
        false => "server:capability_unavailable",
    };
    for (capability, code) in [
        (Capability::View, why(true)),
        (Capability::Control, why(cfg!(feature = "share-to-type"))),
        (Capability::Ask, "not_logged_in"),
    ] {
        let reply = service.handler.person_request(ask(capability));
        assert_eq!(code_of(&reply), code, "{capability:?}");
    }
}

/// The terminal that a person said yes to is held by its id: once it has ended, nothing is shared,
/// whatever another one is called. And no way to give a name gives one with the shape of an id.
#[tokio::test(flavor = "multi_thread")]
async fn text_with_the_shape_of_an_id_shares_that_terminal_or_none() {
    use crate::ipc::Handler;
    use weavr_session::SessionId;
    let service = service();
    let handler = &service.handler;
    let (meant, other) = (service.terminal(), service.terminal());
    let scope = |target: &str| handler.share_scope(&ShareWhat::Session(target.into()));
    assert_eq!(scope(&meant).unwrap().0, Scope::Session(meant.clone()));

    let rename = |alias: &str| Request::Rename {
        target: other.clone(),
        alias: alias.into(),
    };
    let start = Request::StartSession {
        alias: Some(meant.clone()),
        program: None,
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        cols: 80,
        rows: 24,
    };
    for request in [rename(&meant), start] {
        assert_eq!(code_of(&handler.handle(request)), "invalid_alias");
    }
    let info = |id: &str| SessionId::parse(id).unwrap();
    let named = weavr_types::Alias::new(&meant).unwrap();
    // One that has such a name from before.
    handler.registry.rename(&info(&other), named).unwrap();
    assert_eq!(scope(&meant).unwrap().0, Scope::Session(meant.clone()));
    handler.registry.terminate(&info(&meant)).unwrap();
    assert_eq!(scope(&meant).unwrap_err(), Response::NotFound);
    assert_eq!(scope(&other).unwrap().0, Scope::Session(other.clone()));
}

/// AC-12: whatever a relay would allow, a program does not ask it for what it does not open.
#[cfg(not(feature = "share-to-type"))]
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_a_program_refuses_the_choice_that_it_does_not_open() {
    let service = service();
    let whole = weavr_policy::bundle("control").unwrap();
    let typing = [
        &whole[..],
        &[Capability::Control],
        &[Capability::View, Capability::Control],
        &[Capability::Ask, Capability::Control],
    ];
    for capabilities in typing {
        let asked = wants(Scope::Session(NAMED.into()), capabilities);
        assert!(asked.is_live());
        let reply = service.handler.share_live(&asked, asked_nobody);
        assert_eq!(code_of(&reply), "server:capability_unavailable");
    }
}

/// AC-6: the look that a window has at who is there is what lets it go on counting.
#[tokio::test(start_paused = true)]
async fn ac_6_a_window_goes_on_counting_with_each_look_of_its_program() {
    use crate::ipc::{Caller, Handler};
    let service = service();
    let caller = Caller::of(Some(std::process::id()));
    let mut window = service.handler.windows.open_for(caller.pid());
    tokio::spawn(async move { window.follow().await });
    let counts = || service.handler.windows.count();
    let after = |secs| tokio::time::sleep(std::time::Duration::from_secs(secs));
    for _ in 0..4 {
        after(5).await;
        let look = Request::RemoteStatus {};
        let told = service.handler.handle_from(look, caller.clone());
        assert!(matches!(told, Response::Remote(_)));
        assert_eq!(counts(), 1);
    }
    // Another request says nothing about what its person sees.
    after(8).await;
    let _ = service.handler.handle_from(Request::ListSessions, caller);
    after(5).await;
    assert_eq!(counts(), 0);
}

mod live {
    use std::time::Duration;

    use serde_json::{Value, json};
    use weavr_policy::Operation::{self, Type, Watch};
    use weavr_protocol::remote::{ByeReason, RefuseReason, parse_pair_code};
    use weavr_session::SessionId;

    use super::*;
    use crate::ipc::SignWindow;
    use crate::remote_access::access::Ticket;
    use crate::remote_access::access::tests::{GRANT, call_for};
    use crate::remote_access::noise::psk_from_code;

    const OTHER_GRANT: &str = "grt_5152535455565758595a5b5c";
    const VIEW: &[Capability] = &[Capability::View];
    /// Whether this build opens typing too.
    const TYPES: bool = cfg!(feature = "share-to-type");
    /// The widest choice of this build.
    const BOTH: &[Capability] = match TYPES {
        true => &[Capability::View, Capability::Control],
        false => VIEW,
    };
    /// The most that it lets somebody do.
    const MOST: Operation = if TYPES { Type } else { Watch };
    const SOON: Duration = Duration::from_secs(20);

    impl Service {
        /// The relay makes the grant under this id.
        fn made(&self, id: &str, asked: &NewGrant) -> Result<Made, Response> {
            let reply = json!({"id": id, "team_id": "team_1", "team": "Magaza"});
            let owner = crate::account::load(&self.handler.paths).unwrap();
            grants::keep_made(&self.handler.paths, &owner, asked, reply)
        }

        fn share(&self, id: &str, session: &str, capabilities: &[Capability]) -> Response {
            let asked = wants(Scope::Session(session.into()), capabilities);
            self.handler.share_live(&asked, |g| self.made(id, g))
        }

        /// Deniz's browser uses the code.
        fn connects(&self, id: &str, reply: &Response) -> Ticket {
            let Response::SharedLive { code, .. } = reply else {
                panic!("{reply:?}");
            };
            let psk = psk_from_code(&parse_pair_code(&code.0).unwrap());
            let ticket = self.handler.remote.admit(&call_for(id)).unwrap();
            assert_eq!(ticket.pair_begin(), Some(psk));
            ticket.pair_done(&psk, [7; 32], "Firefox").unwrap();
            assert_eq!(ticket.proved(&[7; 32]), Ok(()));
            assert_eq!(ticket.gate().may(Watch, None), Ok(()));
            ticket
        }

        fn copy(&self) -> Vec<String> {
            let copy = grants::local_copy(&self.handler.paths).into_iter();
            copy.map(|held| held.id).collect()
        }

        /// No relay can be asked from here on. The copy names nobody then: what names an account
        /// that is not here is not in force.
        fn cut_off_from_the_relay(&self) {
            let paths = &self.handler.paths;
            let copy = json!(grants::local_copy(paths)).to_string();
            std::fs::write(weavr_client::grants_file(paths), copy).unwrap();
            std::fs::remove_file(crate::account::account_file(paths)).unwrap();
        }
    }

    /// A terminal that deniz is connected to, with a window open here.
    fn shared(capabilities: &[Capability]) -> (Service, SignWindow, String, Ticket) {
        let service = service();
        let window = service.handler.windows.open();
        let session = service.terminal();
        let reply = service.share(GRANT, &session, capabilities);
        let ticket = service.connects(GRANT, &reply);
        (service, window, session, ticket)
    }

    async fn ends(ticket: &Ticket) -> Option<ByeReason> {
        let mut cut = ticket.cut();
        let ended = tokio::time::timeout(SOON, cut.wait_for(Option::is_some)).await;
        *ended.expect("the stream ends").unwrap()
    }

    /// AC-6: what a window needs to name the person, the terminal and what they may do, from the
    /// moment they are there until they are not.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_6_every_window_is_told_who_is_there() {
        for (capabilities, types) in [(VIEW, false), (BOTH, TYPES)] {
            let (service, _window, session, ticket) = shared(capabilities);
            let told = || match service.handler.remote_status() {
                Response::Remote(status) => {
                    assert_eq!(status.connected, [], "no browser of the owner's own");
                    status.watching
                }
                other => panic!("{other:?}"),
            };
            let named = |alias: &str| {
                let [one] = &told()[..] else {
                    panic!("{:?}", told())
                };
                assert_eq!(
                    (one.grant_id.as_str(), one.login.as_str()),
                    (GRANT, "deniz")
                );
                assert_eq!((&one.session_id, one.types), (&session, types));
                assert_eq!(one.alias, alias);
                assert!(weavr_types::ms_of_iso8601(&one.expires_at) > Some(one.since_ms));
            };
            let id = SessionId::parse(&session).unwrap();
            let info = service.handler.registry.find(&id).unwrap();
            named(info.alias.as_str());
            // The same browser once more, and one that has not proved who it is.
            let again = service.handler.remote.admit(&call_for(GRANT)).unwrap();
            named(info.alias.as_str());
            assert_eq!(again.proved(&[7; 32]), Ok(()));
            named(info.alias.as_str());
            drop(ticket);
            let alias = weavr_types::Alias::new("vitrin").unwrap();
            service.handler.registry.rename(&id, alias).unwrap();
            named("vitrin");
            service.cut_off_from_the_relay();
            let _ = service.handler.revoke_grant(GRANT, None);
            assert_eq!(told(), [], "at once, not when the stream is gone");
            drop(again);
        }
    }

    /// R-19: the sign, the lists and `weavr remote` say the name that the terminal has now. So
    /// while it is shared live only a person gives it another one, as with the sharing itself.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_shared_terminal_is_renamed_by_a_person() {
        use crate::ipc::{Caller, Handler};
        let (service, _window, session, ticket) = shared(VIEW);
        let (handler, other) = (&service.handler, service.terminal());
        let pid_of = |id: &str| {
            let id = SessionId::parse(id).unwrap();
            handler.registry.process(&id).unwrap().pid()
        };
        let name_of = |id: &str| {
            let info = handler.registry.find(&SessionId::parse(id).unwrap());
            info.unwrap().alias.to_string()
        };
        let rename = |target: &str, alias: &str, caller: Caller| {
            let request = Request::Rename {
                target: target.into(),
                alias: alias.into(),
            };
            handler.handle_from(request, caller)
        };
        let before = name_of(&session);
        for (target, by) in [(&session, &session), (&session, &other), (&before, &other)] {
            let refused = rename(target, "vitrin", Caller::of(pid_of(by)));
            assert_eq!(code_of(&refused), "refused_from_session");
        }
        let refused = rename(&session, "vitrin", Caller::default());
        assert_eq!(code_of(&refused), "caller_unverified");
        assert_eq!(name_of(&session), before);

        // This program is a person's or not, as the tests were started.
        let me = Caller::of(Some(std::process::id()));
        let person = handler.person_check(&me).is_ok();
        let done = matches!(rename(&session, "vitrin", me), Response::Session { .. });
        assert_eq!((done, name_of(&session) == "vitrin"), (person, person));

        // Any other terminal is renamed as before, and this one too once nothing is shared.
        let inside = || Caller::of(pid_of(&other));
        let done = rename(&other, "testler", inside());
        assert!(matches!(done, Response::Session { .. }), "{done:?}");
        drop(ticket);
        service.handler.remote.keep_shares(|_| false);
        let done = rename(&session, "depo", inside());
        assert!(matches!(done, Response::Session { .. }), "{done:?}");
        assert_eq!(name_of(&session), "depo");
    }

    /// AC-14: who was here is told as well when they are gone again, and before the next look at
    /// it: the windows look once a second.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_14_a_visit_between_two_looks_is_told() {
        let (service, _window, session, ticket) = shared(BOTH);
        drop(ticket);
        let told = || match service.handler.remote_status() {
            Response::Remote(status) => {
                assert_eq!(status.watching, [], "nobody is here now");
                status.shared
            }
            other => panic!("{other:?}"),
        };
        let [one] = &told()[..] else {
            panic!("{:?}", told())
        };
        let named = (one.grant_id.as_str(), one.login.as_str());
        assert_eq!(named, (GRANT, "deniz"));
        assert_eq!((&one.session_id, one.types), (&session, TYPES));
        assert!(one.used_at_ms.is_some() && one.last_here_ms.is_some());
        assert_eq!((one.visits, one.here, one.on_sign), (1, false, true));
        assert!(!one.typed && !one.ended);
        let id = SessionId::parse(&session).unwrap();
        let alias = weavr_types::Alias::new("vitrin").unwrap();
        service.handler.registry.rename(&id, alias).unwrap();
        assert_eq!(told()[0].alias, "vitrin");
        service.cut_off_from_the_relay();
        let _ = service.handler.revoke_grant(GRANT, None);
        let [one] = &told()[..] else {
            panic!("{:?}", told())
        };
        assert!(one.ended && one.on_sign && one.used_at_ms.is_some());
    }

    /// AC-8: with the reasons that every surface knows, and before anybody else is asked.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_8_only_one_terminal_for_one_person_and_an_hour_is_shared() {
        type Change = fn(&mut NewGrant);
        let service = service();
        let changes: [(&str, Change, &str); 5] = [
            (
                "a folder",
                |g| g.scope = Scope::Workspace("wsp_1".into()),
                "server:invalid_request",
            ),
            (
                "the computer",
                |g| g.scope = Scope::Device,
                "server:invalid_request",
            ),
            ("the team", |g| g.grantee = None, "server:invalid_request"),
            (
                "too long",
                |g| g.length = Length::Secs(3601),
                "server:invalid_duration",
            ),
            (
                "no end",
                |g| g.length = Length::Unlimited,
                "server:invalid_duration",
            ),
        ];
        for (what, change, code) in changes {
            for capabilities in [VIEW, BOTH] {
                let mut asked = wants(Scope::Session(NAMED.into()), capabilities);
                change(&mut asked);
                let reply = service.handler.share_live(&asked, asked_nobody);
                assert_eq!(code_of(&reply), code, "{what}");
            }
        }
    }

    /// AC-13, R-13: neither is a part of the other, so no grant is both.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_13_a_live_terminal_is_shared_apart_from_questions() {
        let service = service();
        for with in [Capability::Ask, Capability::Task] {
            let asked = wants(Scope::Session(NAMED.into()), &[with, Capability::View]);
            let reply = service.handler.share_live(&asked, asked_nobody);
            let code = if with.is_open() {
                "server:invalid_request"
            } else {
                "server:capability_unavailable"
            };
            assert_eq!(code_of(&reply), code);
        }
        let session = service.terminal();
        let whole = weavr_policy::bundle("view").unwrap();
        let reply = service.share(GRANT, &session, &whole);
        assert!(matches!(reply, Response::SharedLive { .. }), "{reply:?}");
    }

    /// AC-13, D-5: `weavr grants` lists nothing that does nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_13_a_sharing_whose_code_was_used_up_is_taken_back() {
        let (service, _window, session, _ticket) = shared(VIEW);
        let mut asked = wants(Scope::Session(session), VIEW);
        asked.grantee = Some("elif".into());
        let make = |g: &NewGrant| service.made(OTHER_GRANT, g);
        let reply = service.handler.share_live(&asked, make);
        assert!(matches!(reply, Response::SharedLive { .. }), "{reply:?}");
        let ticket = service
            .handler
            .remote
            .admit(&call_for(OTHER_GRANT))
            .unwrap();
        while ticket.pair_begin().is_some() {}
        drop(ticket);
        assert_eq!(service.copy(), [GRANT, OTHER_GRANT]);
        service.handler.look_at_shares();
        let start = std::time::Instant::now();
        while service.copy() != [GRANT] {
            assert!(start.elapsed() < SOON, "{:?}", service.copy());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(service.handler.remote.shares(GRANT), "it was used");
        assert!(!service.handler.remote.shares(OTHER_GRANT));
    }

    /// WR-SEC-07: the code is in the reply for the owner's eyes, and in no log.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_owner_gets_a_code_and_nobody_else() {
        let service = service();
        let session = service.terminal();
        let reply = service.share(GRANT, &session, VIEW);
        let Response::SharedLive {
            grant,
            code,
            expires_in_secs,
        } = &reply
        else {
            panic!("{reply:?}");
        };
        assert_eq!((&grant["id"], *expires_in_secs), (&json!(GRANT), 300));
        assert_eq!(grant["capabilities"], json!(["view"]));
        assert!(!format!("{reply:?}").contains(&code.0));
        assert!(!grant.to_string().contains(&code.0));
        assert_eq!(service.copy(), [GRANT]);
        let _window = service.handler.windows.open();
        service.connects(GRANT, &reply);
    }

    /// AC-5: the relay is asked afterwards, and its answer changes nothing here.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_5_taking_it_back_never_waits_for_the_relay() {
        let whole = |id: &str| Request::Revoke {
            grant_id: id.into(),
            capability: None,
        };
        let part = Request::Revoke {
            grant_id: GRANT.into(),
            capability: Some(if TYPES { "control" } else { "view" }.into()),
        };
        for request in [Some(whole(GRANT)), Some(part), None] {
            let (service, _window, session, ticket) = shared(BOTH);
            service.cut_off_from_the_relay();
            let _ = service.handler.person_request(whole(OTHER_GRANT));
            assert_eq!(ticket.gate().may(MOST, None), Ok(()));
            // It is over here, whatever the relay says: that is the answer.
            let taken = request.unwrap_or(Request::RevokeSession { target: session });
            let reply = service.handler.person_request(taken.clone());
            assert_eq!(code_of(&reply), "share_ended_here", "{taken:?}");
            assert!(service.copy().is_empty());
            assert_eq!(*ticket.cut().borrow(), Some(ByeReason::EndedByOwner));
            // Taking typing back leaves no watching behind (R-10).
            assert_eq!(ticket.gate().may(Watch, None), Err(ByeReason::EndedByOwner));
            let again = service.handler.remote.admit(&call_for(GRANT)).err();
            assert_eq!(again, Some(RefuseReason::EndedByOwner));
        }
    }

    /// AC-5: with everything else of the terminal the answer says both, that nobody is there any
    /// more and that the rest stands. Where nothing live was shared it is the relay's.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_5_taking_all_of_a_terminal_back_says_what_still_stands() {
        for live in [true, false] {
            let service = service();
            let _window = service.handler.windows.open();
            let session = service.terminal();
            let asks = wants(Scope::Session(session.clone()), &[Capability::Ask]);
            service.made(OTHER_GRANT, &asks).unwrap();
            let elsewhere = wants(Scope::Device, &[Capability::Ask]);
            service.made("grt_616263646566", &elsewhere).unwrap();
            if live {
                service.share(GRANT, &session, VIEW);
            }
            service.cut_off_from_the_relay();
            let taken = Request::RevokeSession { target: session };
            let reply = service.handler.person_request(taken);
            let code = match live {
                true => "share_ended_here_only",
                false => "not_logged_in",
            };
            assert_eq!(code_of(&reply), code);
            assert_eq!(service.copy(), [OTHER_GRANT, "grt_616263646566"]);
            assert!(!service.handler.remote.shares(GRANT));
        }
    }

    /// AC-13, R-13: `weavr revoke --capability` goes to every grant of the person for the
    /// terminal. What this one never held was not taken from it.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_13_taking_questions_back_leaves_the_terminal_shared() {
        let whole = weavr_policy::bundle(if TYPES { "control" } else { "view" }).unwrap();
        for (capability, ends) in [
            ("ask", false),
            ("task", false),
            ("view", true),
            ("control", TYPES),
            ("discover", true),
            ("everything", true),
        ] {
            let (service, _window, _, ticket) = shared(&whole);
            service.cut_off_from_the_relay();
            let reply = service.handler.person_request(Request::Revoke {
                grant_id: GRANT.into(),
                capability: Some(capability.into()),
            });
            let code = if ends {
                "share_ended_here"
            } else {
                "not_logged_in"
            };
            assert_eq!(code_of(&reply), code, "{capability}");
            let ended = ends.then_some(ByeReason::EndedByOwner);
            assert_eq!(*ticket.cut().borrow(), ended, "{capability}");
            assert_eq!(ticket.gate().may(Watch, None).is_err(), ends);
            assert_eq!(ticket.gate().may(Type, None).is_err(), ends || !TYPES);
            assert_eq!(service.handler.remote.shares(GRANT), !ends);
        }
    }

    /// AC-5, R-9: however the session ends, and from its end itself: nothing looks from time to
    /// time here.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_5_the_end_of_the_session_ends_it() {
        let (service, _window, session, ticket) = shared(BOTH);
        service.handler.follow_ended();
        let other = service.terminal();
        let registry = &service.handler.registry;
        registry
            .terminate(&SessionId::parse(&other).unwrap())
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(ticket.gate().may(Watch, None), Ok(()), "another one");
        let process = registry.process(&SessionId::parse(&session).unwrap());
        process.unwrap().write_input(b"exit\r").unwrap();
        assert_eq!(ends(&ticket).await, Some(ByeReason::EndedByOwner));
        assert!(service.handler.remote.admit(&call_for(GRANT)).is_err());
    }

    /// Logged out by another program, or the copy cannot be read: what is not surely granted
    /// ends (WR-SEC-04).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sharing_without_its_grant_in_the_copy_ends() {
        for unreadable in [false, true] {
            let (service, _window, _, ticket) = shared(VIEW);
            service.handler.look_at_shares();
            let file = weavr_client::grants_file(&service.handler.paths);
            if unreadable {
                std::fs::write(file, "[{").unwrap();
            } else {
                std::fs::remove_file(file).unwrap();
            }
            assert_eq!(ends(&ticket).await, Some(ByeReason::EndedByOwner));
        }
    }

    /// The relay takes its time, and meanwhile the session ends or the grant is taken back.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_ended_while_the_relay_was_asked_is_not_shared() {
        for (id, ends_first) in [
            (GRANT, true),
            (GRANT, false),
            ("grt_1/x", false),
            ("", false),
        ] {
            let service = service();
            let _window = service.handler.windows.open();
            let session = service.terminal();
            let asked = wants(Scope::Session(session.clone()), VIEW);
            let reply = service.handler.share_live(&asked, |g| {
                let made = service.made(id, g);
                if ends_first {
                    let session = SessionId::parse(&session).unwrap();
                    service.handler.registry.terminate(&session).unwrap();
                } else if id == GRANT {
                    grants::forget(&service.handler.paths, id);
                }
                made
            });
            assert_eq!(code_of(&reply), "share_failed", "{id}");
            assert!(service.handler.remote.admit(&call_for(id)).is_err());
            assert_eq!(service.copy(), Vec::<String>::new());
        }
    }

    /// R-10, R-13: typing does not stay open beside a new sharing for watching only, nor
    /// watching beside a new one for typing.
    #[tokio::test(flavor = "multi_thread")]
    async fn sharing_again_ends_the_sharing_before_it() {
        for (first, then, kept) in [(BOTH, VIEW, false), (VIEW, BOTH, false), (BOTH, VIEW, true)] {
            let (service, _window, session, ticket) = shared(first);
            let mut asked = wants(Scope::Session(session.clone()), then);
            asked.grantee = Some("elif".into());
            let theirs = "grt_6162636465666768696a6b6c";
            let reply = service
                .handler
                .share_live(&asked, |g| service.made(theirs, g));
            let elif = service.connects(theirs, &reply);
            asked.grantee = Some("Deniz".into());
            let reply = service.handler.share_live(&asked, |g| {
                let made = service.made(OTHER_GRANT, g)?;
                Ok(Made { kept, ..made })
            });
            assert_eq!(*ticket.cut().borrow(), Some(ByeReason::EndedByOwner));
            assert_eq!(elif.gate().may(Watch, None), Ok(()), "somebody else's");
            if kept {
                // An earlier grant that allows more still stands: the new one does not.
                assert_eq!(code_of(&reply), "share_failed");
                assert_eq!(service.copy(), [theirs]);
            } else {
                let again = service.connects(OTHER_GRANT, &reply);
                let types = again.gate().may(Type, None);
                assert_eq!(types.is_ok(), TYPES && then == BOTH, "{types:?}");
                assert_eq!(service.copy(), [theirs, OTHER_GRANT]);
            }
        }
    }

    /// AC-16: what a terminal left behind counts as one from there, also if nothing in its
    /// environment says so any more, and is told the reason of this rule.
    #[cfg(target_os = "linux")]
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_16_what_a_terminal_left_behind_reaches_no_other() {
        use super::super::super::orphans::tests::leaves_two_behind;
        use crate::ipc::{Caller, Handler};
        for (capabilities, is) in [(VIEW, false), (BOTH, TYPES)] {
            let (service, _window, _session, _ticket) = shared(capabilities);
            let handler = &service.handler;
            let dir = tempfile::tempdir().unwrap();
            let (_, left) = leaves_two_behind(handler, dir.path());
            for (pid, name) in left.into_iter().zip(["marked", "unmarked"]) {
                let caller = Caller::of(Some(pid));
                for request in [Request::MayAsk, Request::Inbox, Request::StopDaemon] {
                    let refused = handler.refuses(&request, &caller);
                    let code = refused.map(|reply| code_of(&reply).to_owned());
                    let expected = is.then(|| "shared_to_type".to_owned());
                    assert_eq!(code, expected, "{name} {request:?} {capabilities:?}");
                }
                assert!(handler.refuses(&Request::ListSessions, &caller).is_none());
            }
        }
    }

    /// AC-16: from a terminal that a teammate may type in nothing reaches the others, as from one
    /// that answers a teammate's question; also after the end, once somebody typed there.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_16_a_terminal_that_others_type_in_reaches_no_other() {
        use crate::ipc::{Caller, Handler};
        for (capabilities, types) in [(VIEW, false), (BOTH, false), (BOTH, TYPES)] {
            let (service, _window, session, ticket) = shared(capabilities);
            let other = service.terminal();
            let handler = &service.handler;
            let caller = |id: &str| {
                let id = SessionId::parse(id).unwrap();
                Caller::of(handler.registry.process(&id).unwrap().pid())
            };
            let requests = [
                Request::Attach {
                    target: other.clone(),
                    cols: 80,
                    rows: 24,
                },
                Request::Terminate {
                    target: other.clone(),
                },
                Request::Rename {
                    target: other.clone(),
                    alias: "x".into(),
                },
                Request::MayAsk,
                Request::Inbox,
                Request::StopDaemon,
            ];
            let why = |request: &Request, caller: &Caller| {
                let refused = handler.refuses(request, caller);
                refused.map(|reply| code_of(&reply).to_owned())
            };
            let refused = |caller: &Caller, is: bool| {
                for request in &requests {
                    let code = is.then(|| "shared_to_type".to_owned());
                    assert_eq!(why(request, caller), code, "{request:?} {capabilities:?}");
                }
                assert_eq!(why(&Request::ListSessions, caller), None, "a look goes on");
                // But not into what other agents run.
                let child = weavr_types::Child::new(weavr_types::Kind::Shell, Some("build".into()));
                let stages = serde_json::from_value(json!([{"session_id": other, "alias": "web",
                    "workspace": "/shop", "agent": "x", "name": "X", "stage": null,
                    "background": [child]}]));
                let told = handler.told_to(caller, stages.unwrap());
                let told = serde_json::to_string(&told).unwrap();
                assert_eq!(told.contains("build"), !is, "{told}");
            };
            let types_now = TYPES && capabilities == BOTH;
            refused(&caller(&session), types_now);
            refused(&caller(&other), false);
            // Who cannot be told may be from there: what reaches other terminals is refused.
            let unknown = Caller::default();
            let is_refused = why(&Request::StopDaemon, &unknown).is_some();
            assert_eq!(is_refused, types_now);
            assert_eq!(why(&Request::Inbox, &unknown), None);

            if types {
                ticket.types_in(&session);
            }
            handler.remote.keep_shares(|_| false);
            refused(&caller(&session), types);
            refused(&caller(&other), false);
            assert_eq!(why(&Request::StopDaemon, &unknown).is_some(), types);
            // Logging out does not end what was started there.
            handler.remote.removed();
            refused(&caller(&session), types);

            // Who cannot be told is not from a terminal that has ended.
            let id = SessionId::parse(&session).unwrap();
            handler.registry.terminate(&id).unwrap();
            assert_eq!(why(&Request::StopDaemon, &unknown), None);
        }
    }

    /// R-10: whoever is not to type any more does not go on while the relay is asked, nor when it
    /// says no; then the answer is that this is over and nothing new is shared.
    #[tokio::test(flavor = "multi_thread")]
    async fn typing_ends_before_the_relay_is_asked_for_watching() {
        for (first, then) in [(BOTH, VIEW), (BOTH, BOTH), (VIEW, VIEW), (VIEW, BOTH)] {
            for relay_agrees in [true, false] {
                let (service, _window, session, ticket) = shared(first);
                let narrower = TYPES && first == BOTH && then == VIEW;
                let asked = wants(Scope::Session(session.clone()), then);
                let reply = service.handler.share_live(&asked, |g| {
                    assert_eq!(ticket.cut().borrow().is_some(), narrower);
                    match relay_agrees {
                        true => service.made(OTHER_GRANT, g),
                        false => Err(refusal("server:team_policy_denied")),
                    }
                });
                if relay_agrees {
                    assert!(matches!(reply, Response::SharedLive { .. }));
                    assert_eq!(service.copy(), [OTHER_GRANT]);
                    continue;
                }
                let (code, copy) = match narrower {
                    true => ("typing_ended_only", vec![]),
                    false => ("server:team_policy_denied", vec![GRANT.to_owned()]),
                };
                assert_eq!(code_of(&reply), code);
                assert_eq!(service.copy(), copy);
                assert_eq!(service.handler.remote.shares(GRANT), !narrower);
            }
        }
    }

    /// R-13: two windows that share at the same moment do so one after the other.
    #[tokio::test(flavor = "multi_thread")]
    async fn of_two_sharings_at_once_only_the_later_stands() {
        let service = service();
        let _window = service.handler.windows.open();
        let session = service.terminal();
        let types = wants(Scope::Session(session.clone()), BOTH);
        let watches = wants(Scope::Session(session), VIEW);
        let (asks, second) = std::sync::mpsc::channel();
        std::thread::scope(|threads| {
            let service = &service;
            service.handler.share_live(&types, |g| {
                threads.spawn(move || {
                    service.handler.share_live(&watches, |g| {
                        asks.send(()).unwrap();
                        service.made(OTHER_GRANT, g)
                    })
                });
                let too_early = second.recv_timeout(Duration::from_millis(300));
                assert!(too_early.is_err(), "the second one waits");
                service.made(GRANT, g)
            });
        });
        assert!(!service.handler.remote.shares(GRANT));
        assert!(service.handler.remote.shares(OTHER_GRANT));
        assert_eq!(service.copy(), [OTHER_GRANT]);
    }

    /// WR-SEC-05: what the owner does to a team here ends what is shared live in it here, whatever
    /// the relay says to it; it is not even reached.
    #[tokio::test(flavor = "multi_thread")]
    async fn leaving_a_team_or_removing_somebody_ends_their_sharings_here() {
        let removes = |team: &str, login: Option<&str>| Request::TeamRemove {
            team: team.into(),
            member: "acc_1".into(),
            login: login.map(str::to_owned),
        };
        let team = || "team_1".to_owned();
        let confirm_name = "Magaza".to_owned();
        for (request, ends) in [
            (Request::TeamLeave { team: team() }, true),
            (
                Request::TeamDelete {
                    team: team(),
                    confirm_name,
                },
                true,
            ),
            (removes("team_1", Some("Deniz")), true),
            // From a surface that does not say who.
            (removes("team_1", None), true),
            (removes("team_1", Some("elif")), false),
            (removes("team_2", Some("deniz")), false),
            (
                Request::TeamLeave {
                    team: "team_2".into(),
                },
                false,
            ),
            (
                Request::TeamRename {
                    team: team(),
                    name: "x".into(),
                },
                false,
            ),
        ] {
            let (service, _window, session, ticket) = shared(BOTH);
            let asks = wants(Scope::Session(session), &[Capability::Ask]);
            service.made(OTHER_GRANT, &asks).unwrap();
            service.cut_off_from_the_relay();
            let asked = request.clone();
            let reply = tokio::task::block_in_place(|| service.handler.person_request(asked));
            assert_eq!(code_of(&reply), "not_logged_in");
            let why = ends.then_some(ByeReason::EndedByOwner);
            assert_eq!(*ticket.cut().borrow(), why, "{request:?}");
            // Questions are asked through the relay, which ends that by itself.
            let left: &[_] = if ends {
                &[OTHER_GRANT]
            } else {
                &[GRANT, OTHER_GRANT]
            };
            assert_eq!(service.copy(), left, "{request:?}");
        }
        // The copy lists it no longer where the relay says yes, either.
        let (service, _window, _, _ticket) = shared(VIEW);
        let ended = service
            .handler
            .end_with_team(&Request::TeamLeave { team: team() });
        assert_eq!(ended, [GRANT]);
        assert_eq!(service.copy(), Vec::<String>::new());
    }

    /// What ended at the relay, in a browser or by a team, ends here with the next look at its
    /// list. A list that did not come, or says nothing, ends nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_the_relay_does_not_list_any_more_ends_here() {
        let listed =
            |id: &str, capabilities: Value| json!({"id": id, "capabilities": capabilities});
        let all = json!(["discover", "status", "view", "control"]);
        let given = |given: Value| {
            Ok(Response::Json {
                value: json!({"given": given, "received": []}),
            })
        };
        for (reply, stands) in [
            (given(json!([listed(GRANT, all.clone())])), true),
            (given(json!([listed(OTHER_GRANT, all.clone())])), false),
            (given(json!([])), false),
            // Typing was taken back there: that is the end of this sharing (R-10).
            (given(json!([listed(GRANT, json!(["view"]))])), !TYPES),
            (given(json!([{"id": GRANT}])), true),
            (Err(refusal("unreachable")), true),
            (Ok(Response::Json { value: json!({}) }), true),
            (Ok(Response::Saved), true),
        ] {
            let (service, _window, _, ticket) = shared(BOTH);
            let what = format!("{reply:?}");
            service.handler.compare_shares(async { reply }).await;
            assert_eq!(ticket.cut().borrow().is_none(), stands, "{what}");
            assert_eq!(service.copy().is_empty(), !stands, "{what}");
        }

        // Not asked at all while nothing is shared; and what is shared meanwhile stays.
        let service = service();
        let _window = service.handler.windows.open();
        let not_asked = async { panic!("the relay is asked") };
        service.handler.compare_shares(not_asked).await;
        let (first, second) = (service.terminal(), service.terminal());
        service.share(GRANT, &first, VIEW);
        let list = async {
            service.share(OTHER_GRANT, &second, VIEW);
            given(json!([]))
        };
        service.handler.compare_shares(list).await;
        assert!(!service.handler.remote.shares(GRANT));
        assert!(service.handler.remote.shares(OTHER_GRANT));
        assert_eq!(service.copy(), [OTHER_GRANT]);
    }
}
