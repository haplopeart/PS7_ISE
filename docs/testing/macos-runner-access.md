# Running builds and tests on your own Mac from here

**Short answer: yes.** Register the Mac as a **self-hosted GitHub Actions runner**, and I can push a
commit, start a job on that machine with `gh workflow run`, read its full log and download what it
uploads - the same loop I already run against GitHub's macOS runners, minus the queue that cancelled
`v2.2.0` and the wait for Apple hardware to be available at all.

One thing to read before deciding: **this repository is public**, and that changes the security
answer. See [the honest part](#the-honest-part).

---

## Why it is worth it

| | GitHub's `macos-15` runner | Your Mac as a runner |
| --- | --- | --- |
| Queue | Apple hardware is scarce: `v2.2.0` sat ~15 min and was cancelled with no log; the re-run needed two attempts | none, the machine is yours |
| Cost | billed minutes on macOS runners | free |
| What it can prove | that the artifact *builds* | that the artifact *runs*: launch it, screenshot it, run the checklist |
| Iteration | a push and a tag each time | `gh workflow run` and read the log |

The last row is the reason to do it. `docs/testing/cross-platform.md` asks for evidence a build farm
cannot produce - a window on screen, a menu that opens, `Start-Job` returning a number. On your own
machine all of that is scriptable, so the parts that can be automated stop depending on you being at
the keyboard, and you are left with the parts that need eyes.

---

## The honest part

GitHub's own guidance is that self-hosted runners belong on **private** repositories, because a fork
of a public repository can open a pull request whose workflow executes on your machine. This repo is
public, so the rule that has to hold is:

> **A workflow that targets the `ps7ise-mac` label must never be triggered by a pull request.**

That is achievable and it is the whole mitigation: use `workflow_dispatch` (only someone with write
access can start it - that is you and me) and, if needed, `push` to a branch you control. Never add
`pull_request` or `pull_request_target` to a job with `runs-on: [self-hosted, ...]`. With that in
place, code reaches your Mac only through a job you or I deliberately start.

Still worth knowing:

- The job runs as **your user**, with your files and your keychain unlocked if you are logged in. A
  separate macOS user account for the runner is the cautious version; the cost is that GUI checks
  then need that account signed in.
- Anyone with **write** access to the repository can start a dispatched job. Today that is you.
- The runner caches source and build outputs on disk. `--ephemeral` makes it deregister after each
  job; the service form restarts it, so you do not re-run `config.sh` every time.
- Nothing about this is invisible: Settings → Actions → Runners lists the machine, its labels, and
  every job it has run, and one click removes it.

---

## Setting it up (about ten minutes, on the Mac)

1. **GitHub → this repository → Settings → Actions → Runners → New self-hosted runner**, choose
   macOS / arm64. The page prints a download URL and a registration token that expires in an hour.

2. On the Mac, following that page, with the two additions in bold:

   ```bash
   mkdir -p ~/actions-runner && cd ~/actions-runner
   curl -o runner.tar.gz -L \
     https://github.com/actions/runner/releases/download/v<version>/actions-runner-osx-arm64-v<version>.tar.gz
   tar -xzf runner.tar.gz
   ./config.sh --url https://github.com/haplopeart/PS7_ISE --token <token from the page> \
       --labels **ps7ise-mac** --ephemeral --unattended
   ./svc.sh install && ./svc.sh start      # optional: keep it listening after logout/reboot
   ```

   The label is what matters: the workflow below asks for `ps7ise-mac` by name, so no other workflow
   in your account can land on this machine by accident, and no workflow written for generic
   `macos` will run there either.

3. Install what the build needs once - the point of owning the hardware:

   ```bash
   brew install --cask dotnet-sdk10 powershell rust
   rustup show && pwsh --version && dotnet --list-sdks
   ```

   (Check the current cask names; if `dotnet-sdk10` is not the LTS any more, take the LTS.)

4. Tell me it is there. `gh api repos/haplopeart/PS7_ISE/actions/runners` shows it as `online`, and
   from then on I can dispatch jobs at it.

This is a service installed on your account, which `AGENTS.md` rightly forbids for *our packages* -
it is not our package, it is a developer-box decision of yours, like installing Rust. The rule about
packages still holds: nothing we ship touches accounts, groups or services.

---

## The workflow that makes it useful

`macos-check.yml`. Dispatch-only, and the comment saying so is load-bearing:

```yaml
# Runs the black-box checklist on a real Mac. Dispatch-only on purpose: this repository is public,
# and a workflow that reaches a self-hosted runner must never be triggered by a pull request, because
# a fork's PR would then execute on someone's machine. See docs/testing/macos-runner-access.md.
name: macos check
on:
  workflow_dispatch:
    inputs:
      version:
        description: release artifact to test, blank to build HEAD
        default: ''

jobs:
  check:
    runs-on: [self-hosted, macOS, ps7ise-mac]
    steps:
      - uses: actions/checkout@v4

      - name: Build
        run: pwsh ./build.ps1 -SkipVersionBump -Package

      - name: Engine gate, no window involved
        run: pwsh ./engine-protocol-test.ps1 -dist ./dist

      - name: Jobs, from a framework-dependent PowerShell
        run: |
          ./dist/enable-jobs.sh || exit 1
          ./dist/enable-jobs.sh --disable

      - name: Launch the app and capture what it draws
        run: |
          ./dist/PS7_ISE & app=$!
          sleep 8
          screencapture -x "$RUNNER_TEMP/ps7ise.png"
          kill $app
        # A locked screen has no window server to draw on: GUI steps need the Mac logged in and
        # unlocked. The three steps above work headless whether it is or not.

      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: macos-check
          path: |
            /tmp/ps7ise-engine.log
            ${{ runner.temp }}/ps7ise.png
```

With that in the repository, "does it still work on macOS" stops being a question for you: I dispatch
it, read the log, and look at the screenshot.

---

## The other option, and when it is better

A persistent path **into** the Mac - Tailscale between this Windows box and the Mac, plus SSH - lets
me run commands there directly rather than through a job: useful for the interactive items on the
checklist (open a file from the launcher, watch the console react, try a second display), which a CI
job cannot see. It is also more surface to trust, needs you to keep both ends connected, and gets you
no artifact. Do it later if you want interactive debugging; the runner covers the "did the build
regress" question that comes up every day.

What neither option does is **sign or notarise** the macOS artifact: that needs a Developer ID
certificate from Apple's Developer Program ($99/year) and a notary key, and until then the release
notes keep telling people to clear the quarantine flag.
