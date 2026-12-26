# ADR-0012: Windows code signing with the SignPath Foundation

- **Status:** Superseded by: ADR-0021
- **Date:** 2026-12-22
- **Decided by:** Founder

## Context and options

An unsigned `weavr.exe` triggers a Windows warning. One large cloud signing service is not available to the project. The remaining options are the SignPath Foundation (free, for open source, with conditions) and Certum (paid yearly).

## Decision

Windows files are signed through the SignPath Foundation. If the application is rejected, Certum is considered again.

## Consequences

- Before applying, a version must have been released, the build must be verifiable in GitHub Actions, and the repository must be public (OQ-10, OQ-11, OQ-12).
- The product page and the download page get a "Code signing policy" section with roles and a privacy statement.
- The signature of each release is approved by hand; accounts use two-factor authentication.
