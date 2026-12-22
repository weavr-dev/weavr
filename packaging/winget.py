"""Writes the winget manifests of a published release, ready for microsoft/winget-pkgs.

    python packaging/winget.py 0.1.0 out/winget

The address and SHA-256 come from https://weavr.dev/releases/<version>.json, so only a tagged
release can be packaged. Check the result with `winget validate <folder>`.
"""

import json
import pathlib
import sys
import urllib.request

ID, SCHEMA = "Weavr.Weavr", "1.10.0"


def manifests(release):
    version, windows = release["version"], release["targets"]["windows-x86_64"]
    head = f"PackageIdentifier: {ID}\nPackageVersion: {version}\n"

    def kind(name):
        url = f"https://aka.ms/winget-manifest.{name}.{SCHEMA}.schema.json"
        return f"# yaml-language-server: $schema={url}\n\n{head}", f"ManifestType: {name}\nManifestVersion: {SCHEMA}\n"

    top, end = kind("version")
    yield f"{ID}.yaml", f"{top}DefaultLocale: en-US\n{end}"
    top, end = kind("installer")
    yield f"{ID}.installer.yaml", f"""{top}InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: weavr.exe
  PortableCommandAlias: weavr
- RelativeFilePath: weavr-core.exe
  PortableCommandAlias: weavr-core
Commands:
- weavr
ReleaseDate: {release["date"][:10]}
Installers:
- Architecture: x64
  InstallerUrl: {windows["url"]}
  InstallerSha256: {windows["sha256"].upper()}
{end}"""
    top, end = kind("defaultLocale")
    yield f"{ID}.locale.en-US.yaml", f"""{top}PackageLocale: en-US
Publisher: Weavr
PublisherUrl: https://weavr.dev
PackageName: Weavr
PackageUrl: https://weavr.dev
License: Apache-2.0
ShortDescription: Terminal sessions and coding agents in tabs and panes, with permissioned questions from teammates.
Description: |-
  Weavr keeps terminal sessions in tabs and panes and leaves them running when the window
  closes. It finds the coding agents in them and asks them read-only questions. An account is
  optional; with one, teammates can ask your agent, only with your permission and approval.
Moniker: weavr
Tags:
- agents
- cli
- terminal
- terminal-multiplexer
- tui
{end}"""


def main():
    version, out = sys.argv[1], pathlib.Path(sys.argv[2])
    with urllib.request.urlopen(f"https://weavr.dev/releases/{version}.json", timeout=60) as answer:
        release = json.load(answer)
    assert release["version"] == version, release["version"]
    folder = out / "manifests" / ID[0].lower() / ID.replace(".", "/") / version
    folder.mkdir(parents=True, exist_ok=True)
    for name, text in manifests(release):
        (folder / name).write_text(text, encoding="utf-8", newline="\n")
    print(folder.as_posix())


if __name__ == "__main__":
    main()
