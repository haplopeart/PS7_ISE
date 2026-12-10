# Package flavor

One file, one line: `release` or `test`. It decides what the packages are *called*, which is the
difference between a build that installs beside the release and one that replaces it.

| | `release` | `test` |
| --- | --- | --- |
| `.deb` / `.rpm` / Arch package name | `ps7ise` | `ps7ise-test` |
| Install folder | `/opt/ps7ise` | `/opt/ps7ise-test` |
| Command | `ps7ise` | `ps7ise-test` |
| Desktop entry and icon | `ps7ise` | `ps7ise-test` |
| AppImage file | `PS7ISE-<v>-x86_64.AppImage` | `PS7ISE-<v>-test-x86_64.AppImage` |
| Windows installer | `PS7ISE-Setup.exe` → `C:\Program Files\HCW\PS7ISE` | `PS7ISE-Test-Setup.exe` → `C:\Program Files\HCW\PS7ISE-Test` |

Naming *is* the whole side-by-side mechanism, and it is worth saying why nothing stronger is used. A
Linux package manager keys an install to one thing: the package name. Install `ps7ise` 2.4.0 over
`ps7ise` 2.3.1 and it replaces it, whatever the two programs were built from - so the Test build takes
a different name, and a different folder, command, desktop entry and icon with it, and the two coexist
because they are two different packages by the package manager's own definition.

`Conflicts:` and `Provides:` were the earlier idea and are deliberately not used. `Provides: ps7ise`
would tell the resolver this test build *is* the release - so a later `dnf install ps7ise` would be
satisfied by it, and `rpm -qf` on a file would name the wrong package - which is a lie told to the one
component that has to be exactly right. `Conflicts:` is not needed either, because two packages with
different names and no shared file paths never conflict.

`main` carries `release`; the `Test` branch carries `test`. That line, plus the version numbers and the
NSIS identity strings, is the entire difference between the two branches' packaging.

**Flip them together.** `PS7ISE-Installer.nsi` on `Test` builds the same identity for Windows. A branch
that changes one file and not the other ships a Linux test package and a Windows release installer
under one version number, which is exactly the confusion the naming exists to prevent.
