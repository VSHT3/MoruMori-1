# Lend a Windows computer to MoruMori-1: it plays games against itself and
# keeps the positions, which is what the network learns from.
#
#   volunteer.cmd setup NAME              download, build and check the engine (a few minutes, once)
#   volunteer.cmd start [TIME] [THREADS]  play in the background for TIME: 8h (the default), 45m,
#                                         or 0 for until `stop`; THREADS defaults to all cores but two
#                                         (all, if there are four or fewer)
#   volunteer.cmd status                  is it running, how much is made
#   volunteer.cmd stop                    end after the games in progress (seconds)
#   volunteer.cmd pack                    put the finished data in one file to send us
#
# The first time, copy the line from README.md ("Lend us a computer"); setup
# then puts this script and volunteer.cmd, which starts it, in the folder below.
#
# For Windows 10 and 11 as they come, no admin rights. Setup offers to install
# Rust in your home folder; it brings everything needed to build the engine.
#
# Everything else lives in morumori-volunteer in your home folder (or
# $env:VOLUNTEER_DIR); deleting that folder removes all of it. The games run at
# the lowest priority, so anything you do comes first. They pause while a laptop
# runs on battery or saves energy and stop when less than 5 GB of disk is left.
# Nothing is sent anywhere by itself: `pack` makes one file and you send it to
# Damian or Alexander however you like.
#
# This is scripts/volunteer.sh for Windows: same settings, same files, and
# `volunteer.sh check` takes its packs. Keep this file plain ASCII: Windows
# PowerShell 5.1 would misread anything else.
param([string]$Command, [string]$First, [string]$Second)

# These lines are the same as in volunteer.sh and change together with them.
$TAG = '393ccefa720dacab032e7ac40fa78230bdb824d8'   # a tag or a commit
$GEN = 'v031d'
$BENCH = '1250777'
$DATAGEN = 'nodes 3600 sibmen 250 600 1000 sibnodes 1800 win 600 moves'
$CHUNK = 2000000          # positions per file: about 64 MB
$MIN_FREE_GB = 5
$ZIP = "https://github.com/VSHT3/MoruMori-1/archive/$TAG.zip"
$TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'   # the one that needs no Visual Studio
$NODES = $DATAGEN.Split(' ')[1]               # they are in the files' names

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$DAMIAN = "Dami$([char]0xE1)n"

function Die($text) { Write-Host "volunteer: $text" -ForegroundColor Red; exit 1 }

# Smart App Control and the rules of some schools and companies allow scripts
# only a small part of the language; nothing below would work.
if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') {
    Die 'this computer does not allow scripts like this one (Smart App Control, or a rule of your school or company)'
}

$dir = $env:VOLUNTEER_DIR
if (-not $dir) { $dir = Join-Path $env:USERPROFILE 'morumori-volunteer' }
$dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($dir)
$bin = "$dir\MoruMori-1-$GEN.exe"
$system = "$env:SystemRoot\System32"
$english = [Globalization.CultureInfo]::InvariantCulture
$utf8 = New-Object Text.UTF8Encoding $false

function Say($text) { [IO.File]::AppendAllText("$dir\run.log", "[$(Get-Date (Get-Date).ToUniversalTime() -Format s)Z] $text`r`n", $utf8) }
function Stamp { [DateTime]::UtcNow.ToString('yyyyMMdd\THHmmss\Z', $english) }
function Now { [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }
function At([long]$seconds) { [DateTimeOffset]::FromUnixTimeSeconds($seconds).LocalDateTime.ToString('ddd HH:mm', $english) }
function FreeGB { [Math]::Floor((New-Object IO.DriveInfo $dir).AvailableFreeSpace / 1GB) }
function Records($folder) {
    $bytes = (Get-ChildItem -LiteralPath $folder -Filter *.bin | Measure-Object Length -Sum).Sum
    [long][Math]::Floor($bytes / 32)
}
function Plural([int]$n) { if ($n -gt 1) { "$n threads" } else { "$n thread" } }
function Until([long]$end) { if ($end) { "until $(At $end)" } else { 'until stop' } }
function LastLine { if (Test-Path -LiteralPath "$dir\run.log") { "$(Get-Content -LiteralPath "$dir\run.log" -Tail 1)" } else { '' } }

# How to call this script again, for the window the user is in now.
function Hint($what) {
    if ("$([Environment]::CurrentDirectory.TrimEnd('\'))\morumori-volunteer" -eq $dir) { "morumori-volunteer\volunteer.cmd $what" }
    else { "powershell -ExecutionPolicy Bypass -File `"$dir\volunteer.ps1`" $what" }
}

# A lock is a named object of Windows, gone when its owner ends in whatever
# way, so a crash or a restart never leaves the script believing it still runs.
function LockName($name) { "Global\morumori-$name-$($dir.ToLowerInvariant().Replace('\', '/'))" }
function Lock($name) {
    $new = $false
    try { $lock = [Threading.Mutex]::new($false, (LockName $name), [ref]$new) } catch [UnauthorizedAccessException] { return $null }
    if ($new) { $lock } else { $lock.Dispose() }
}
function Locked($name) {
    $lock = $null
    try { $there = [Threading.Mutex]::TryOpenExisting((LockName $name), [ref]$lock) }
    catch [UnauthorizedAccessException] { return $true }   # started from an admin window
    if ($there) { $lock.Dispose() }
    $there
}

# What PowerShell cannot do by itself: pause a process, ask about the power,
# keep the computer awake. The compiler behind Add-Type cannot write to a path
# with letters outside the system's alphabet, as TEMP has for some users.
function LoadNative {
    $temp = $env:TEMP, $env:TMP
    $env:TEMP = $env:TMP = "$env:ProgramData\morumori-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $env:TEMP | Out-Null
    try { Compile } finally {
        Remove-Item -LiteralPath $env:TEMP -Recurse -Force -ErrorAction SilentlyContinue
        $env:TEMP, $env:TMP = $temp
    }
}
function Compile {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Native {
    [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
    [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
    [DllImport("kernel32.dll")] public static extern bool IsProcessorFeaturePresent(uint feature);
    [DllImport("kernel32.dll")] static extern uint SetThreadExecutionState(uint flags);
    [DllImport("kernel32.dll")] static extern bool GetSystemPowerStatus(byte[] status);
    [DllImport("powrprof.dll")] static extern uint PowerSettingRegisterNotification(
        ref Guid setting, uint flags, ref Subscription to, out IntPtr handle);
    delegate uint Changed(IntPtr context, uint type, IntPtr setting);
    [StructLayout(LayoutKind.Sequential)] struct Subscription { public Changed Call; public IntPtr Context; }
    static Subscription subscription;
    static volatile int saver;

    // Energy saver as of Windows 11 24H2, which also works on mains power, is
    // only told to those who subscribe; the current state comes at once.
    public static uint WatchSaver() {
        Guid energySaver = new Guid("550E8400-E29B-41D4-A716-446655440000");
        subscription.Call = delegate(IntPtr context, uint type, IntPtr setting) {
            if (type == 0x8013) saver = Marshal.ReadInt32(setting, 20);
            return 0;
        };
        IntPtr handle;
        return PowerSettingRegisterNotification(ref energySaver, 2, ref subscription, out handle);
    }
    public static string Paused() {
        byte[] status = new byte[12];
        GetSystemPowerStatus(status);
        if (status[0] == 0) return "on battery";
        return saver != 0 || status[3] == 1 ? "energy saver" : "";
    }
    public static void KeepAwake(bool on) { SetThreadExecutionState(on ? 0x80000001 : 0x80000000); }
}
'@
}
function PowerPause { [Native]::Paused() }

# An engine whose script was ended from outside (Task Manager) plays on alone.
function StopLeftover {
    Get-Process -Name 'MoruMori-1-v*' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and [IO.Path]::GetDirectoryName($_.Path) -eq $dir } | Stop-Process -Force -PassThru |
        ForEach-Object { $_.WaitForExit() }
}

# A file cut off by a crash or a power cut may end inside a record, or in
# zeros that Windows never got to fill. Keep the records whole and the moves
# file (two bytes a record) the same length.
function Tidy($file) {
    $moves = "$file.moves"
    $r = [IO.File]::Open($file, 'Open', 'ReadWrite')
    $m = [IO.File]::Open($moves, 'OpenOrCreate', 'ReadWrite')
    try {
        $records = [long][Math]::Min([Math]::Floor($r.Length / 32), [Math]::Floor($m.Length / 2))
        $board = New-Object byte[] 8
        $move = New-Object byte[] 2
        while ($records -gt 0) {
            $r.Position = ($records - 1) * 32; [void]$r.Read($board, 0, 8)
            $m.Position = ($records - 1) * 2; [void]$m.Read($move, 0, 2)
            if ([BitConverter]::ToUInt64($board, 0) -and [BitConverter]::ToUInt16($move, 0)) { break }
            $records--
        }
        $r.SetLength($records * 32)
        $m.SetLength($records * 2)
    } finally { $r.Close(); $m.Close() }
    if ($records) { Move-Item -LiteralPath $moves, $file -Destination "$dir\data\done" }   # pack looks for the .bin
    else { Remove-Item -LiteralPath $moves, $file }
    $records
}

# What a run that was cut off left behind: an engine that plays on alone, and
# its file. Only for when nothing is running.
function Leftovers {
    StopLeftover
    Remove-Item "$dir\data\current\*.stop"
    Get-ChildItem -LiteralPath "$dir\data\current" -Filter *.bin | ForEach-Object { [void](Tidy $_.FullName) }
}

# Runs a program with everything it prints going to the build log.
function Logged($program, $arguments) {
    $ErrorActionPreference = 'Continue'   # words on stderr are not an error
    & $program $arguments 2>&1 | ForEach-Object { "$_" } | Out-File -LiteralPath "$dir\build.log" -Append -Encoding utf8
    $LASTEXITCODE -eq 0
}

# Downloads into the current folder: curl.exe cannot write to every path.
function Download($url, $name) {
    & "$system\curl.exe" -fsSL --retry 3 -o $name $url
    if ($LASTEXITCODE) { Die "could not download $url" }
}

function Setup($name) {
    $name = $name.ToLowerInvariant()
    if ($name -cnotmatch '^[a-z0-9][a-z0-9-]{1,23}\z') { Die 'setup needs a name for your data: 2-24 letters (without accents), digits or dashes, e.g. setup peter' }
    if ($name -eq 'yourname') { Die 'put a name of your own in place of yourname, e.g. setup peter' }
    if (-not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        Die 'this needs 64-bit Windows on an Intel or AMD processor, and the normal PowerShell, not the one marked (x86)'
    }
    if (-not (Test-Path -LiteralPath "$system\tar.exe") -or -not (Test-Path -LiteralPath "$system\curl.exe")) { Die 'this Windows is too old: run Windows Update first' }
    New-Item -ItemType Directory -Force "$dir\data\current", "$dir\data\done", "$dir\out" | Out-Null
    $lock = Lock 'setup'
    if (-not $lock) { Die 'setup is already running in another window' }
    if (Locked 'run') { Die 'it is running; stop it first' }
    # A pack is of one engine and one name.
    Leftovers
    if (Get-ChildItem -LiteralPath "$dir\data\done" -Filter *.bin | Where-Object { $_.Name -cnotlike "vol-$name-n$NODES-$GEN-*" }) {
        Die "you have finished data of an older engine or under another name: pack it and send it first, with: $(Hint 'pack')"
    }
    Set-Location -LiteralPath $dir
    LoadNative

    $cargoHome = $env:CARGO_HOME
    if (-not $cargoHome) { $cargoHome = "$env:USERPROFILE\.cargo" }
    $rustup = "$cargoHome\bin\rustup.exe"
    if (-not (Test-Path -LiteralPath $rustup)) {
        $answer = Read-Host "Rust is not installed. Install it into $cargoHome (no admin needed)? [y/N]"
        if ($answer -notmatch '^\s*y') { Die 'Rust is needed: run setup again and answer y, or install it yourself from https://rustup.rs' }
        Write-Host 'installing Rust'
        Download 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe' 'rustup-init.exe'
        $env:RUSTUP_INIT_SKIP_PATH_CHECK = 'yes'
        $ok = Logged "$dir\rustup-init.exe" @('-y', '--profile', 'minimal', '--default-host', 'x86_64-pc-windows-gnu', '--default-toolchain', $TOOLCHAIN)
        Remove-Item -LiteralPath "$dir\rustup-init.exe"
        if (-not $ok) { Die "Rust could not be installed; send $dir\build.log to $DAMIAN or Alexander" }
    } elseif (-not (Logged $rustup @('toolchain', 'install', $TOOLCHAIN, '--profile', 'minimal', '--no-self-update'))) {
        Die "Rust's $TOOLCHAIN could not be installed; send $dir\build.log to $DAMIAN or Alexander"
    }

    [IO.File]::WriteAllText("$dir\name", "$name`n")
    if ($PSCommandPath -ne "$dir\volunteer.ps1") { Copy-Item -LiteralPath $PSCommandPath "$dir\volunteer.ps1" }
    # PSModulePath: from a window of the newer PowerShell 7 this one would
    # otherwise load the other's modules and fail.
    [IO.File]::WriteAllText("$dir\volunteer.cmd", "@setlocal`r`n@set PSModulePath=`r`n@powershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0volunteer.ps1`" %*`r`n")

    $src = "$dir\src-$GEN"
    if (Test-Path -LiteralPath $src) { Remove-Item -LiteralPath $src -Recurse -Force }
    Write-Host "downloading MoruMori-1 $GEN"
    Download $ZIP 'src.zip'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory("$dir\src.zip", $src)
    Remove-Item -LiteralPath "$dir\src.zip"
    Write-Host "building it for this computer (a few minutes; log in $dir\build.log)"
    # Rust's own linker: the other one in the toolchain fails when the user's
    # name has a letter outside the system's alphabet. There is no profile
    # guided build here: this toolchain comes without what it needs.
    $env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-cpu=native', '-Clinker=rust-lld', '-Clinker-flavor=ld.lld', '-Clink-self-contained=yes') -join [char]0x1F
    Set-Location -LiteralPath (Get-ChildItem -LiteralPath $src -Directory)[0].FullName
    $ok = Logged $rustup @('run', $TOOLCHAIN, 'cargo', 'build', '--release', '--target-dir', 'target')
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
    if (-not $ok) {
        Get-Content -LiteralPath "$dir\build.log" -Tail 15 | Write-Host
        Die "the build failed; send $dir\build.log to $DAMIAN or Alexander"
    }
    # The node count of `bench` is the engine's fingerprint: any other number
    # means another engine or network, and its games would be no use.
    $built = "$PWD\target\release\MoruMori-1.exe"
    $line = "$(& $built bench | Select-Object -Last 1)"
    if ($line.Split(' ')[0] -ne $BENCH) { Die "the engine benches '$line', not ${BENCH}: send $dir\build.log to $DAMIAN or Alexander" }
    Copy-Item -LiteralPath $built $bin
    Set-Location -LiteralPath $dir
    Remove-Item -LiteralPath $src -Recurse -Force -ErrorAction SilentlyContinue   # a virus scanner may still be reading; the next setup clears it
    Get-ChildItem -LiteralPath $dir -Filter 'MoruMori-1-v*.exe' | Where-Object { $_.FullName -ne $bin } | Remove-Item
    Write-Host "ready: $($line.Split(' ')[2]) nodes/s on one core, bench $BENCH."
    if (-not [Native]::IsProcessorFeaturePresent(40)) {
        Write-Host 'this processor is an older one, without AVX2: the engine plays the same games on it, but several times slower.'
    }
    Write-Host "start with: $(Hint 'start')"
}

function Start-Games($time, $threads) {
    if (-not (Test-Path -LiteralPath $bin) -or -not (Test-Path -LiteralPath "$dir\name")) { Die 'run setup first (setup NAME)' }
    if (Locked 'setup') { Die 'setup is still at work in another window' }
    if (Locked 'run') { Die 'already running; see status' }
    if (-not $time) { $time = '8h' }
    if ($time -cnotmatch '^(0|[0-9]{1,5}[hm])\z') { Die "TIME is like 8h, 45m or 0 (until stop), not '$time'" }
    $seconds = 0
    if ($time -cmatch 'h') { $seconds = [long]$time.TrimEnd('h') * 3600 } elseif ($time -cmatch 'm') { $seconds = [long]$time.TrimEnd('m') * 60 }
    $cores = [Environment]::ProcessorCount
    if (-not $threads) { $threads = $cores; if ($threads -gt 4) { $threads -= 2 } }
    # Not more threads than cores: a slip like 1000 would bring the computer to its knees.
    if ("$threads" -notmatch '^[1-9][0-9]{0,3}\z' -or [int]$threads -gt $cores) {
        Die "THREADS is a number from 1 to $cores, the cores of this computer, not '$threads'"
    }
    $end = 0
    if ($seconds) { $end = (Now) + $seconds }
    Remove-Item -LiteralPath "$dir\STOP" -ErrorAction SilentlyContinue
    # A window of its own, hidden: closing this one does not end it.
    $loop = Start-Process "$system\WindowsPowerShell\v1.0\powershell.exe" -WindowStyle Hidden -WorkingDirectory $dir -PassThru `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$dir\volunteer.ps1`" _run $end $threads"
    while (-not (Locked 'run') -or "$(Get-Content -LiteralPath "$dir\run.info" -ErrorAction SilentlyContinue)" -ne "$end $threads") {
        if (-not $loop.WaitForExit(200)) { continue }
        if (Locked 'run') { Die 'already running; see status' }
        Die "it did not start; send $dir\run.log to $DAMIAN or Alexander"
    }
    Write-Host "running on $(Plural $threads), $(Until $end)."
    Write-Host "close this window if you like. status: $(Hint 'status')"
}

# The background loop: one file of CHUNK positions after another.
function Run([long]$end, [int]$threads) {
    $lock = Lock 'run'
    if (-not $lock) { exit 1 }
    $engine = $null
    $reason = ''
    # Why to stop, or nothing.
    function Halt {
        if (Test-Path -LiteralPath "$dir\STOP") { 'stop asked' }
        elseif ($end -and (Now) -ge $end) { 'time is up' }
        elseif ((FreeGB) -lt $MIN_FREE_GB) { "less than $MIN_FREE_GB GB of disk left" }
    }
    try {
        [Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'Idle'   # the engine inherits it
        LoadNative
        [void][Native]::WatchSaver()
        $name = (Get-Content -LiteralPath "$dir\name" -TotalCount 1).Trim()
        [IO.File]::WriteAllText("$dir\run.info", "$end $threads")
        Say "start: $(Plural $threads), $(Until $end)"
        Leftovers
        $paused = ''
        while (-not ($reason = Halt)) {
            if ($why = PowerPause) {
                if ($why -ne $paused) { Say "${why}: paused"; $paused = $why }
                Start-Sleep 10
                continue
            }
            $f = "vol-$name-n$NODES-$GEN-$(Stamp).bin"
            Say "file data/current/$f$(if ($paused) { ', on power again' })"
            $paused = ''
            $engine = Start-Process $bin -WorkingDirectory $dir -NoNewWindow -PassThru `
                -ArgumentList "datagen data/current/$f threads $threads $DATAGEN positions $CHUNK" `
                -RedirectStandardOutput "$dir\datagen.out" -RedirectStandardError "$dir\datagen.err"
            [void]$engine.Handle   # or its exit code is lost
            $halting = $false
            [Native]::KeepAwake($true)   # it still sleeps when a lid closes
            while (-not $engine.WaitForExit(5000)) {
                if ($halting) { continue }
                $why = PowerPause
                if (Halt) {
                    # The engine's own stop: it ends after the games in progress.
                    [IO.File]::WriteAllText("$dir\data\current\$f.stop", '')
                    $halting = $true
                    $why = ''
                }
                if ($why -and -not $paused) {
                    [void][Native]::NtSuspendProcess($engine.Handle)
                    [Native]::KeepAwake($false)
                    Say "${why}: paused"
                } elseif ($paused -and -not $why) {
                    [void][Native]::NtResumeProcess($engine.Handle)
                    [Native]::KeepAwake($true)
                    Say $(if ($halting) { 'resumed, to end the games' } else { 'on power again: resumed' })
                }
                $paused = $why
            }
            [Native]::KeepAwake($false)
            $failed = $engine.ExitCode -ne 0
            Get-Content -LiteralPath "$dir\datagen.out", "$dir\datagen.err" | Out-File -LiteralPath "$dir\datagen.log" -Append -Encoding utf8
            Remove-Item -LiteralPath "$dir\data\current\$f.stop" -ErrorAction SilentlyContinue
            $records = 0
            if (Test-Path -LiteralPath "$dir\data\current\$f") { $records = Tidy "$dir\data\current\$f" }
            Say "file done: $records positions"
            if ($failed) {
                Say 'the engine ended with an error, see datagen.log'
                if (-not $records) { $reason = 'the engine does not work, see datagen.log'; break }
            }
        }
    } catch {
        $reason = "error: $_ ($($_.InvocationInfo.ScriptLineNumber))"
        if ($engine -and -not $engine.HasExited) { $engine.Kill() }
    }
    Say "end: $reason"
    Remove-Item -LiteralPath "$dir\STOP" -ErrorAction SilentlyContinue
    $lock.Dispose()
}

function Status {
    if (-not (Test-Path -LiteralPath "$dir\data")) { Die 'nothing here yet; run setup first' }
    $last = LastLine
    if (Locked 'run') {
        $end, $threads = "$(Get-Content -LiteralPath "$dir\run.info")".Split(' ')
        $pause = if ($last -match '\] (.*): paused') { ", paused ($($Matches[1]))" } else { '' }
        Write-Host "running on $(Plural $threads), $(Until $end)$pause"
        $speed = Get-ChildItem -Path "$dir\datagen.out", "$dir\datagen.log" -ErrorAction SilentlyContinue | ForEach-Object {
            Get-Content -LiteralPath $_.FullName -Tail 50 | Select-String '(\d+) positions/s' | Select-Object -Last 1 } | Select-Object -First 1
        if ($speed) { Write-Host "speed: $($speed.Matches[0].Groups[1].Value) positions a second" }
    } elseif ($last -match '\] end: (.*)') { Write-Host "not running (last run: $($Matches[1]))" }
    elseif ($last) { Write-Host "not running (the last run was cut off, perhaps by a restart; nothing is lost, go on with: $(Hint 'start') or take what there is with: $(Hint 'pack'))" }
    else { Write-Host 'not running' }
    $done = Records "$dir\data\done"
    Write-Host "$($done + (Records "$dir\data\current")) positions made, $done of them ready to pack"
    $packs = @(Get-ChildItem -LiteralPath "$dir\out" -Filter *.tar.gz)
    if ($packs) { Write-Host "packed, waiting to be sent: $($packs.FullName -join ' ')" }
}

function Stop-Games {
    if (-not (Locked 'run')) { StopLeftover; Write-Host 'not running'; return }
    [IO.File]::WriteAllText("$dir\STOP", '')
    Write-Host 'stopping after the games in progress'
}

function Pack {
    if (-not (Test-Path -LiteralPath $bin) -or -not (Test-Path -LiteralPath "$dir\name")) { Die 'run setup first' }
    $lock = Lock 'pack'
    if (-not $lock) { Die 'pack is already running in another window' }
    # What a pack that was cut off had taken goes back first.
    Get-ChildItem -LiteralPath "$dir\data" -Directory -Filter 'pack-*' | ForEach-Object {
        Get-ChildItem -LiteralPath $_.FullName -Filter 'vol-*' | Move-Item -Destination "$dir\data\done"
        Remove-Item -LiteralPath $_.FullName -Recurse
    }
    if (-not (Locked 'run')) { Leftovers }
    $files = @(Get-ChildItem -LiteralPath "$dir\data\done" -Filter *.bin | Sort-Object Name | ForEach-Object { $_.Name })
    if (-not $files) { Die "nothing finished yet: a file is ready every $CHUNK positions, or after stop" }
    $name = (Get-Content -LiteralPath "$dir\name" -TotalCount 1).Trim()
    $stamp = Stamp
    $out = "morumori-$name-$GEN-$stamp.tar.gz"
    $stage = "$dir\data\pack-$stamp"
    New-Item -ItemType Directory $stage | Out-Null
    $cpu = (Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0').ProcessorNameString.Trim()
    $manifest = @("name $name", "generation $GEN", "tag $TAG", "bench $("$(& $bin bench | Select-Object -Last 1)".Split(' ')[0])",
        "datagen $DATAGEN", "cpu $cpu", "system Windows $([Environment]::OSVersion.Version) x86_64")
    $total = 0
    foreach ($f in $files) {
        Move-Item -LiteralPath "$dir\data\done\$f", "$dir\data\done\$f.moves" -Destination $stage
        $n = (Get-Item -LiteralPath "$stage\$f").Length / 32
        $total += $n
        $sums = "$stage\$f", "$stage\$f.moves" | ForEach-Object { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant() }
        $manifest += "file $f $n $sums"
    }
    [IO.File]::WriteAllText("$stage\MANIFEST", ($manifest -join "`n") + "`n", $utf8)
    # From inside the folder and with short names: tar.exe cannot open every path.
    Set-Location -LiteralPath $stage
    $members = @('MANIFEST') + @($files | ForEach-Object { $_; "$_.moves" })
    & "$system\tar.exe" --format ustar -czf "../../out/$out.part" $members
    $ok = $LASTEXITCODE -eq 0
    if ($ok) { & "$system\tar.exe" -tzf "../../out/$out.part" | Out-Null; $ok = $LASTEXITCODE -eq 0 }
    Set-Location -LiteralPath $dir
    if (-not $ok) {
        Get-ChildItem -LiteralPath $stage -Filter 'vol-*' | Move-Item -Destination "$dir\data\done"
        Remove-Item -LiteralPath $stage -Recurse
        Remove-Item -LiteralPath "$dir\out\$out.part" -ErrorAction SilentlyContinue
        Die "packing failed; your data is untouched in $dir\data\done"
    }
    Move-Item -LiteralPath "$dir\out\$out.part" "$dir\out\$out"
    Remove-Item -LiteralPath $stage -Recurse
    $size = ((Get-Item -LiteralPath "$dir\out\$out").Length / 1MB).ToString('0.0', $english)
    Write-Host "$total positions in $dir\out\$out ($size MB)"
    Write-Host "send that file to $DAMIAN or Alexander (Google Drive, WeTransfer, ...); after that you can delete it."
}

switch ($Command) {
    'setup' { Setup $First }
    'start' { Start-Games $First $Second }
    '_run' { Run $First $Second }
    'status' { Status }
    'stop' { Stop-Games }
    'pack' { Pack }
    default {
        Get-Content -LiteralPath $PSCommandPath -TotalCount 10 | Select-Object -Skip 3 | ForEach-Object { $_ -replace '^# ?', '' } | Write-Host
        exit 2
    }
}
