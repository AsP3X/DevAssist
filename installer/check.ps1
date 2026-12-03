<#
.SYNOPSIS
  Checks what installer\build.ps1 wrote before it is published.

.DESCRIPTION
  Reads only. It never runs an installer or a program. It exits with 0 when
  all of these hold, and otherwise names each thing that is wrong and exits
  with 1:

    - The folder holds exactly these five files, none of them empty:
        devassist-<version>-setup.exe     setup wizard
        devassist-<version>-x64.msi       Windows Installer package
        devassist-<version>-x64.exe       the terminal app
        devassist-gui-<version>-win64.exe the window
        SHA256SUMS.txt
    - SHA256SUMS.txt has LF line endings and one "<sha256>  <name>" line for
      each of the other four files, and each hash is that file's.
    - The two plain programs are byte for byte the files in target\release.
    - The MSI (opened read-only): its File table has devassist.exe and
      devassist-gui.exe; its Shortcut table has "DevAssist" opening the window
      and "DevAssist Terminal" opening the terminal app; its UpgradeCode is
      the fixed one; its ProductVersion is the version; its Environment table
      has the one PATH entry, removed again on uninstall; its RemoveFile
      table removes exactly self-update's leftovers (below) from the install
      folder on uninstall.
    - installer\devassist.iss: the fixed AppId; both programs under [Files];
      [Icons] "DevAssist" opens devassist-gui.exe and "DevAssist Terminal"
      opens devassist.exe; CloseApplications=yes; [UninstallDelete] removes
      exactly self-update's leftovers (below) from {app}; SetupIconFile
      names devassist.ico.

  Self-update's leftovers, for each program: <exe>.old* (the replaced
  program, .old to .old9), <exe>.*.new (an unfinished download,
  <exe>.<pid>.new) and <exe>.new (the same from older versions). Nothing
  wider: the wizard lets the user pick a folder that may hold other files.

  Self-update looks for these file names (crates/devassist-core/src/update.rs).
  A release that misses one breaks the update of every installed copy.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File installer\check.ps1
#>
[CmdletBinding()]
param(
    # The version to expect. Default: the one in Cargo.toml.
    [string]$Version,
    # The folder to check. Default: target\installer.
    [string]$Folder,
    # Where the plain programs come from. Default: target\release.
    [string]$Release,
    # The setup wizard's script. Default: installer\devassist.iss.
    [string]$Script
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

if (-not $Version) {
    $manifest = Get-Content (Join-Path $root 'Cargo.toml') -Raw
    if ($manifest -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw 'Cargo.toml has no version.'
    }
    $Version = $Matches[1]
}
if (-not $Folder) { $Folder = Join-Path $root 'target\installer' }
if (-not $Release) { $Release = Join-Path $root 'target\release' }
if (-not $Script) { $Script = Join-Path $PSScriptRoot 'devassist.iss' }

$UpgradeCode = '{F21E52B4-5D95-42C8-9E4A-C266FB78B010}'
$AppId = '{{1DBB2B4D-916B-47F1-821B-22FF796C63A2}'
$Terminal = 'devassist.exe'
$Window = 'devassist-gui.exe'
# What uninstall removes beside the programs. The names come from fresh_for,
# free_aside and clean_up_beside in crates/devassist-core/src/update.rs.
$leftovers = foreach ($program in @($Terminal, $Window)) {
    "$program.old*"
    "$program.*.new"
    "$program.new"
}

$setup = "devassist-$Version-setup.exe"
$msi = "devassist-$Version-x64.msi"
$plainTerminal = "devassist-$Version-x64.exe"
$plainWindow = "devassist-gui-$Version-win64.exe"
$sums = 'SHA256SUMS.txt'
$expected = @($setup, $msi, $plainTerminal, $plainWindow, $sums)

$problems = New-Object System.Collections.Generic.List[string]
function Add-Problem([string]$text) { $problems.Add($text) }

# Names of files that are present and not empty.
$present = @{}

# ---- the five files
if (-not (Test-Path -LiteralPath $Folder -PathType Container)) {
    Add-Problem "the folder $Folder does not exist"
} else {
    $files = @(Get-ChildItem -LiteralPath $Folder -Force)
    foreach ($name in $expected) {
        $file = $files | Where-Object { $_.Name -ceq $name }
        if (-not $file) {
            Add-Problem "missing: $name"
        } elseif ($file.PSIsContainer) {
            Add-Problem "$name is a folder, not a file"
        } elseif ($file.Length -eq 0) {
            Add-Problem "empty: $name"
        } else {
            $present[$name] = $file.FullName
        }
    }
    foreach ($file in $files) {
        if ($expected -cnotcontains $file.Name) {
            Add-Problem "not one of the five files: $($file.Name)"
        }
    }
}

function Get-Sha256([string]$path) {
    (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# ---- SHA256SUMS.txt
if ($present.ContainsKey($sums)) {
    $bytes = [IO.File]::ReadAllBytes($present[$sums])
    $text = [Text.Encoding]::ASCII.GetString($bytes)
    if ($text.Contains("`r")) {
        Add-Problem "$sums has CR characters; it must have LF line endings only"
    }
    if (-not $text.EndsWith("`n")) {
        Add-Problem "$sums does not end with a line ending"
    }
    $listed = @{}
    $lines = $text.Replace("`r", '').Split("`n") | Where-Object { $_ -ne '' }
    foreach ($line in $lines) {
        if ($line -cnotmatch '^([0-9a-f]{64})  (\S.*)$') {
            Add-Problem "$sums has a line that is not '<sha256>  <name>': $line"
            continue
        }
        $hash = $Matches[1]
        $name = $Matches[2]
        if ($listed.ContainsKey($name)) {
            Add-Problem "$sums lists $name more than once"
            continue
        }
        $listed[$name] = $hash
        if ($expected -cnotcontains $name -or $name -ceq $sums) {
            Add-Problem "$sums lists a file it should not: $name"
        }
    }
    foreach ($name in @($setup, $msi, $plainTerminal, $plainWindow)) {
        if (-not $listed.ContainsKey($name)) {
            Add-Problem "$sums has no line for $name"
        } elseif ($present.ContainsKey($name) -and $listed[$name] -cne (Get-Sha256 $present[$name])) {
            Add-Problem "$sums has the wrong hash for $name"
        }
    }
}

# ---- the plain programs are the built ones
foreach ($pair in @(@($plainTerminal, $Terminal), @($plainWindow, $Window))) {
    $built = Join-Path $Release $pair[1]
    if (-not (Test-Path -LiteralPath $built -PathType Leaf)) {
        Add-Problem "cannot compare $($pair[0]): $built is missing"
    } elseif ($present.ContainsKey($pair[0]) -and (Get-Sha256 $present[$pair[0]]) -cne (Get-Sha256 $built)) {
        Add-Problem "$($pair[0]) is not the same file as $built"
    }
}

# ---- the MSI's tables

# Runs a query on an MSI opened read-only and returns each row as an array of
# its columns' text. COM calls go through InvokeMember: the Installer object
# has no type information that Windows PowerShell 5.1 could bind to.
function Read-MsiRows($database, [string]$query, [int]$columns) {
    $view = $database.GetType().InvokeMember('OpenView', 'InvokeMethod', $null, $database, @($query))
    try {
        [void]$view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null)
        while ($true) {
            $record = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null)
            if ($null -eq $record) { break }
            $row = foreach ($i in 1..$columns) {
                [string]$record.GetType().InvokeMember('StringData', 'GetProperty', $null, $record, @($i))
            }
            [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($record)
            , @($row)
        }
    } finally {
        [void]$view.GetType().InvokeMember('Close', 'InvokeMethod', $null, $view, $null)
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($view)
    }
}

# A FileName or Name column holds "SHORT~1.EXE|long name.exe" or one name.
function Get-LongName([string]$value) { ($value -split '\|')[-1] }

if ($present.ContainsKey($msi)) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    # 0: msiOpenDatabaseModeReadOnly.
    $database = $installer.GetType().InvokeMember('OpenDatabase', 'InvokeMethod', $null, $installer, @($present[$msi], 0))
    try {
        # File key -> long file name.
        $fileNames = @{}
        foreach ($row in @(Read-MsiRows $database 'SELECT `File`, `FileName` FROM `File`' 2)) {
            $fileNames[$row[0]] = Get-LongName $row[1]
        }
        foreach ($name in @($Terminal, $Window)) {
            if (@($fileNames.Values) -cnotcontains $name) {
                Add-Problem "the MSI's File table has no $name"
            }
        }

        # Shortcut name -> the file names its targets come to.
        $shortcuts = @{}
        foreach ($row in @(Read-MsiRows $database 'SELECT `Name`, `Target` FROM `Shortcut`' 2)) {
            $name = Get-LongName $row[0]
            $target = $row[1]
            if ($target -match '^\[#(.+)\]$') {
                $target = $fileNames[$Matches[1]]
            } elseif ($target -match '^\[INSTALLFOLDER\]([^\\\[\]]+)$') {
                $target = $Matches[1]
            } else {
                $target = "(not a file of the package: $target)"
            }
            if (-not $shortcuts.ContainsKey($name)) { $shortcuts[$name] = @() }
            $shortcuts[$name] += $target
        }
        foreach ($pair in @(@('DevAssist', $Window), @('DevAssist Terminal', $Terminal))) {
            $name = $pair[0]
            $want = $pair[1]
            if (-not $shortcuts.ContainsKey($name)) {
                Add-Problem "the MSI has no shortcut ""$name"""
            } elseif ($shortcuts[$name].Count -ne 1) {
                Add-Problem "the MSI has $($shortcuts[$name].Count) shortcuts ""$name"""
            } elseif ($shortcuts[$name][0] -cne $want) {
                Add-Problem "the MSI's shortcut ""$name"" opens $($shortcuts[$name][0]), not $want"
            } elseif (@($fileNames.Values) -cnotcontains $want) {
                Add-Problem "the MSI's shortcut ""$name"" opens $want, which the package does not install"
            }
        }

        $codes = @(Read-MsiRows $database 'SELECT `Value` FROM `Property` WHERE `Property` = ''UpgradeCode''' 1)
        if ($codes.Count -ne 1 -or $codes[0][0] -ne $UpgradeCode) {
            Add-Problem "the MSI's UpgradeCode is not $UpgradeCode"
        }
        $versions = @(Read-MsiRows $database 'SELECT `Value` FROM `Property` WHERE `Property` = ''ProductVersion''' 1)
        if ($versions.Count -ne 1 -or $versions[0][0] -cne $Version) {
            Add-Problem "the MSI's ProductVersion is not $Version"
        }

        # The one row must be  Name "=-*PATH", Value "[~];[INSTALLFOLDER]":
        #   =  create or set it on install
        #   -  remove it on uninstall (Permanent="no"; without the "-" the
        #      folder would stay on PATH after uninstall)
        #   *  in the system environment, not the user's
        #   [~];[INSTALLFOLDER]  the folder added at the end of the PATH
        $environment = @(Read-MsiRows $database 'SELECT `Name`, `Value` FROM `Environment`' 2)
        if ($environment.Count -ne 1 -or $environment[0][0] -cne '=-*PATH' -or $environment[0][1] -cne '[~];[INSTALLFOLDER]') {
            $seen = ($environment | ForEach-Object { "$($_[0]) = $($_[1])" }) -join '; '
            Add-Problem "the MSI's Environment table is not the one row =-*PATH = [~];[INSTALLFOLDER] (removed on uninstall); it holds: $seen"
        }

        # RemoveFile: each of self-update's leftovers, in the install folder,
        # removed on uninstall (InstallMode 2, or 3 for install and
        # uninstall), and no other row.
        $removes = @{}
        # An MSI without any RemoveFile row has no such table at all.
        $rows = @()
        try { $rows = @(Read-MsiRows $database 'SELECT `FileName`, `DirProperty`, `InstallMode` FROM `RemoveFile`' 3) } catch { }
        foreach ($row in $rows) {
            $removes[(Get-LongName $row[0])] = $row
        }
        foreach ($name in $leftovers) {
            if (-not $removes.ContainsKey($name)) {
                Add-Problem "the MSI does not remove $name on uninstall (no RemoveFile row)"
                continue
            }
            $row = $removes[$name]
            if ($row[1] -cne 'INSTALLFOLDER') {
                Add-Problem "the MSI removes $name from $($row[1]), not from INSTALLFOLDER"
            }
            if (@('2', '3') -notcontains $row[2]) {
                Add-Problem "the MSI's RemoveFile row $name is not done on uninstall (InstallMode $($row[2]))"
            }
        }
        foreach ($name in $removes.Keys) {
            if (@($leftovers) -cnotcontains $name) {
                Add-Problem "the MSI removes a file that is not one of self-update's leftovers: $name"
            }
        }
    } finally {
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($database)
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($installer)
    }
}

# ---- the setup wizard's script

# Sections of an Inno Setup script: name -> its lines, with each {#Name} of a
# #define put in. Comments and preprocessor lines are left out.
function Read-InnoScript([string]$path) {
    $raw = Get-Content -LiteralPath $path
    $defines = @{}
    foreach ($line in $raw) {
        if ($line -match '^\s*#define\s+(\w+)\s+"([^"]*)"' -and -not $defines.ContainsKey($Matches[1])) {
            $defines[$Matches[1]] = $Matches[2]
        }
    }
    $sections = @{}
    $section = ''
    foreach ($line in $raw) {
        $line = $line.Trim()
        if ($line -eq '' -or $line.StartsWith(';') -or $line.StartsWith('#') -or $line.StartsWith('//')) { continue }
        if ($line -match '^\[(\w+)\]$') {
            $section = $Matches[1]
            if (-not $sections.ContainsKey($section)) { $sections[$section] = @() }
            continue
        }
        for ($i = 0; $i -lt 5 -and $line -match '\{#(\w+)\}'; $i++) {
            $name = $Matches[1]
            if (-not $defines.ContainsKey($name)) { break }
            $line = $line.Replace("{#$name}", $defines[$name])
        }
        if ($section) { $sections[$section] += $line }
    }
    $sections
}

# The "Name: value; Name: "value"" parameters of one entry.
function Get-InnoEntry([string]$line) {
    $entry = @{}
    foreach ($m in [regex]::Matches($line, '(\w+):\s*(?:"((?:[^"]|"")*)"|([^;]*))')) {
        $value = if ($m.Groups[2].Success) { $m.Groups[2].Value.Replace('""', '"') } else { $m.Groups[3].Value.Trim() }
        $entry[$m.Groups[1].Value] = $value
    }
    $entry
}

if (-not (Test-Path -LiteralPath $Script -PathType Leaf)) {
    Add-Problem "the setup script $Script is missing"
} else {
    $iss = Read-InnoScript $Script
    $directives = @{}
    foreach ($line in @($iss['Setup'])) {
        if ($line -match '^(\w+)\s*=\s*(.*)$') { $directives[$Matches[1]] = $Matches[2].Trim() }
    }
    if ($directives['AppId'] -cne $AppId) {
        Add-Problem "devassist.iss: AppId is not $AppId"
    }
    if ($directives['CloseApplications'] -ne 'yes') {
        Add-Problem 'devassist.iss: CloseApplications is not yes'
    }
    if (-not $directives['SetupIconFile'] -or (Split-Path -Leaf $directives['SetupIconFile']) -ne 'devassist.ico') {
        Add-Problem 'devassist.iss: SetupIconFile does not name devassist.ico'
    }

    $installed = foreach ($line in @($iss['Files'])) {
        $entry = Get-InnoEntry $line
        if ($entry['DestDir'] -ne '{app}') { continue }
        if ($entry['DestName']) { $entry['DestName'] } elseif ($entry['Source']) { Split-Path -Leaf $entry['Source'] }
    }
    foreach ($name in @($Terminal, $Window)) {
        if (@($installed) -cnotcontains $name) {
            Add-Problem "devassist.iss: [Files] does not put $name into {app}"
        }
    }

    $icons = @(@($iss['Icons']) | ForEach-Object { Get-InnoEntry $_ })
    foreach ($pair in @(@('DevAssist', $Window), @('DevAssist Terminal', $Terminal))) {
        $name = '{autoprograms}\' + $pair[0]
        $found = @($icons | Where-Object { $_['Name'] -ceq $name })
        if ($found.Count -ne 1) {
            Add-Problem "devassist.iss: [Icons] has $($found.Count) entries ""$name"""
        } elseif ($found[0]['Filename'] -cne ('{app}\' + $pair[1])) {
            Add-Problem "devassist.iss: [Icons] ""$name"" opens $($found[0]['Filename']), not {app}\$($pair[1])"
        }
    }

    # [UninstallDelete]: exactly self-update's leftovers in {app}, as files.
    $deletes = @(@($iss['UninstallDelete']) | ForEach-Object { Get-InnoEntry $_ })
    $deleted = @($deletes | Where-Object { $_['Type'] -eq 'files' } | ForEach-Object { $_['Name'] })
    foreach ($name in $leftovers) {
        if ($deleted -cnotcontains ('{app}\' + $name)) {
            Add-Problem "devassist.iss: [UninstallDelete] has no files entry for {app}\$name"
        }
    }
    foreach ($entry in $deletes) {
        $name = $entry['Name']
        if ($entry['Type'] -ne 'files' -or @($leftovers | ForEach-Object { '{app}\' + $_ }) -cnotcontains $name) {
            Add-Problem "devassist.iss: [UninstallDelete] removes something that is not one of self-update's leftovers: $($entry['Type']) $name"
        }
    }
}

# ---- the verdict
if ($problems.Count -gt 0) {
    foreach ($problem in $problems) { Write-Host "check: $problem" }
    Write-Host "check: $($problems.Count) problem(s) in $Folder for version $Version"
    exit 1
}
Write-Host "check: the five files for version $Version in $Folder are as they should be"
exit 0
