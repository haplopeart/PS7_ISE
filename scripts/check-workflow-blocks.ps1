<#
.SYNOPSIS
Checks that no line inside a workflow's `run: |` block is flush-left enough to close the block.

.DESCRIPTION
A block scalar's indentation comes from its first line, and any shorter line ends it. A heredoc body or a
pasted script that starts at column 0 therefore turns the rest of a shell script into YAML: the workflow is
rejected, the run completes "failed" with no jobs and no log, and nothing says which line. This is the same
class of mistake as the apostrophe that closed a single-quoted `bash -c '...'` and ran pacman on the runner -
both are quoting, both were measured here, and neither shows up until CI has already gone.

Run it before pushing a workflow change; CI cannot run it for you, because a rejected workflow runs nothing.

.EXAMPLE
pwsh -File scripts/check-workflow-blocks.ps1 .github/workflows/build.yml
#>
param([string]$Path = '.github/workflows/build.yml')

$ErrorActionPreference = 'Stop'
$lines = ((Get-Content $Path -Raw) -replace "`r", '') -split "`n"
$bad = 0
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -notmatch '^(\s*)(run|shell):\s*[|>]-?\d*\s*$') { continue }
    $keyIndent = $Matches[1].Length
    $base = -1
    for ($j = $i + 1; $j -lt $lines.Count; $j++) {
        $line = $lines[$j]
        if ($line.Trim() -eq '') { continue }
        $ind = $line.Length - $line.TrimStart(' ').Length
        if ($base -lt 0) { $base = $ind; continue }
        if ($ind -ge $base) { continue }
        # Below the block's indentation is only legal once the block has ended, which means the line is a key
        # of the mapping that holds `run:` - `shell: bash`, `- name: ...`. Anything else is the script.
        if ($line -match '^\s*(-\s+)?[\w."-]+:(\s+\S.*|\s*)$' -and $ind -le $keyIndent) { break }
        $bad++
        "{0}:{1}: indent {2}, block starts at {3}: {4}" -f $Path, ($j + 1), $ind, $base, $line.Trim()
    }
}
if ($bad) { throw "$bad line(s) would close a run block in $Path" }
"OK: every line of every run/shell block in $Path keeps the block's indentation"
