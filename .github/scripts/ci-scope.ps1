# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

# The PR checkout is the merge result. Compare it with the base parent.
# Treat renames as delete + add so a code file renamed to .md still runs CI.
param([string] $Base)

$ErrorActionPreference = 'Stop'
if ($Base -cnotmatch '^[0-9a-f]{40}$') { return 'full' }
$paths = @(git -c core.quotepath=false diff --name-only --no-renames $Base HEAD --)
if ($LASTEXITCODE -ne 0 -or !$paths.Count -or ($paths -cnotlike '*.md')) { return 'full' }
if ($paths -clike 'docs/manual/*') { return 'manual' }
return 'docs'
