<#
.SYNOPSIS
    Loopback fake DJI Goggles 3 for the g3workbench install pipeline. No hardware needed.

.DESCRIPTION
    A mock proves ORDERING and REFUSAL logic. It never proves what the real device does.
    Everything the real headset would answer is answered here by a table of recognised
    command forms, and a form that is not in the table is refused with rc 127 and logged as
    UNRECOGNISED, so a harness run can assert that it never issued a form the mock was not
    written against.

    Modes (exactly one):
      -Serve -Port N     Run the fake device: a TCP server on 127.0.0.1:N holding the whole
                         device filesystem in memory. Runs until a quit control request.
      -BuildShim -OutDir D   Compile D\adb.exe, a tiny console exe that forwards its argv to
                         the server named by $env:g3workbench_MOCK_PORT, so scripts that call the
                         real `adb` by name (scripts\preflight.ps1) run unmodified.

    Wire (client -> server): int32 argc, argc x (int32 len, utf8 bytes), int32 len, blob.
    Wire (server -> client): int32 rc, then stdout, stderr and blob as (int32 len, bytes).
    Verbs: shell <script> | exec-out <argv...> | push-blob <remote> (+blob) | pull <remote>
           | devices | version | __ctl <sub> [arg].   `-s SERIAL` may precede any verb.
    Control subs: reset, log, readout, mark <label>, fault <json>, clear-faults, mode <present|
                  absent>, revive, df <json>, set-file <path> <mode> (+blob), quit.

    Command forms recognised (each is built by integrations\toolya\device.rs, src\backup.rs,
    src\exec_probe.rs or scripts\preflight.ps1; none is invented):
      id -u | getenforce | getprop P | the four-property loop of preflight row 3
      if [ -e|-d P ]; then printf 1; else printf 0; fi          device.rs flag()
      [ ! -L P ] / [ -d|-f|-e P ] chains joined by &&           device.rs confined(), start()
      mkdir -p / touch / chmod / mv -f / cp -f / rm -f / rm -rf / sync / printf > P
      printf '%s' 'G' > marker && setsid sh inject.sh ... &     device.rs start()
      pidof dji_glasses | cat P                                 device.rs observe()/start()
      the mods listing loop                                     device.rs listed_mods()
      both exec-probe scripts (RAN=n form, and the retired bare-number form preflight uses)
      the backup copy step, listing step and restore verify step  src\backup.rs
      preflight rows 4, 5, 8 and 9 and the tree listing         scripts\preflight.ps1
    Transfer: adb_client push/pull in device.rs are modelled by push-blob / pull.

    Fault injection (control `fault`, JSON {name, ...}); names and fields:
      write-fails-after-N     {N, path?}   every mutation under path after the Nth fails ENOSPC
      short-write             {path?, fraction?, count?}  the next count writes keep only a part
      nonzero-exit            {pattern, rc?, count?}      matching command exits rc, no effect
      read-back-mismatch      {path?, count?}  the next count reads of path return flipped bytes
      device-dies-mid-transaction {pattern?, after?, when?}  link drops at the Nth matching
                              command, before or after its effect; until `revive` all fail

    Event log: every request and every filesystem mutation gets one entry with a strictly
    increasing seq. Entries of kind cmd are requests, kind effect are mutations (op, path, ok),
    kind mark are harness markers.

    DEVICE-SPECIFIC NUMBERS are in the MOCK CONSTANTS block below. They are MOCK-ONLY: none was
    read from a headset. The command that would produce each real value is beside it.
#>
[CmdletBinding()]
param(
    [switch]$Serve,
    [int]$Port = 0,
    [switch]$BuildShim,
    [string]$OutDir = '',
    [string]$Bundle = ''
)

$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------------------
# MOCK CONSTANTS. MOCK-ONLY values; the real ones need a headset (UNVERIFIED-DEVICE).
# ---------------------------------------------------------------------------------------
$MOCK_SERIAL      = 'MOCK0001'                                   # adb devices (real serial unknown)
$MOCK_DISPLAY_ID  = 'v01.00.1600'                                # adb shell getprop ro.build.display.id; pin per docs/FIRMWARE-PIN.md
$MOCK_INCREMENTAL = '38460'                                      # adb shell getprop ro.build.version.incremental; member of preflight $PIN_ACCEPTED
$MOCK_FINGERPRINT = 'DJI/zv902/zv902:10/MOCK/38460:user/release-keys'  # adb shell getprop ro.build.fingerprint; layout per preflight row 3
$MOCK_SLOT        = '_a'                                         # adb shell getprop ro.boot.slot_suffix
$MOCK_EMMC_INDEX  = '2'                                          # adb shell cat /blackbox/system/sys_perf/emmc_index
$ROOT_DIR         = '/vendor/natartos'                           # device.rs:7
$BOOT_PATH        = '/data/.natartos_bootcount'                  # device.rs:8
$DISABLED_PATH    = '/data/.natartos_disabled'                   # device.rs:9
$GEN_MARKER       = '/data/local/tmp/gogglesctl-generation'      # device.rs start()
$DEFAULT_BUNDLE   = Join-Path -Path (Split-Path -Path $PSScriptRoot -Parent) -ChildPath 'reference\goggles-backend\references\natartos-offline'

# ---------------------------------------------------------------------------------------
# Shim build (client side). Plain C#; argv is forwarded, nothing is interpreted here.
# ---------------------------------------------------------------------------------------
if ($BuildShim) {
    if ($OutDir -eq '') { throw '-BuildShim needs -OutDir' }
    $null = New-Item -ItemType Directory -Force -Path $OutDir
    $exe = Join-Path -Path $OutDir -ChildPath 'adb.exe'
    $src = @'
using System;
using System.IO;
using System.Net.Sockets;
using System.Text;
public static class g3workbenchAdbShim {
    static void Put(BinaryWriter w, byte[] b) { w.Write((int)b.Length); w.Write(b); }
    public static int Main(string[] argv) {
        string port = Environment.GetEnvironmentVariable("g3workbench_MOCK_PORT");
        if (string.IsNullOrEmpty(port)) { Console.Error.WriteLine("adb shim: g3workbench_MOCK_PORT is not set"); return 1; }
        string serial = null;
        int at = 0;
        if (argv.Length >= 2 && argv[0] == "-s") { serial = argv[1]; at = 2; }
        string[] rest = new string[argv.Length - at];
        Array.Copy(argv, at, rest, 0, rest.Length);
        byte[] blob = new byte[0];
        string pullLocal = null;
        if (rest.Length == 3 && rest[0] == "push") { blob = File.ReadAllBytes(rest[1]); rest = new string[] { "push-blob", rest[2] }; }
        else if (rest.Length == 3 && rest[0] == "pull") { pullLocal = rest[2]; rest = new string[] { "pull", rest[1] }; }
        string[] send;
        if (serial != null) { send = new string[rest.Length + 2]; send[0] = "-s"; send[1] = serial; Array.Copy(rest, 0, send, 2, rest.Length); }
        else { send = rest; }
        using (TcpClient c = new TcpClient("127.0.0.1", int.Parse(port))) {
            NetworkStream ns = c.GetStream();
            BinaryWriter w = new BinaryWriter(ns);
            w.Write((int)send.Length);
            foreach (string s in send) { Put(w, Encoding.UTF8.GetBytes(s)); }
            Put(w, blob);
            w.Flush();
            BinaryReader r = new BinaryReader(ns);
            int rc = r.ReadInt32();
            byte[] o = r.ReadBytes(r.ReadInt32());
            byte[] e = r.ReadBytes(r.ReadInt32());
            byte[] b = r.ReadBytes(r.ReadInt32());
            Stream so = Console.OpenStandardOutput(); so.Write(o, 0, o.Length); so.Flush();
            Stream se = Console.OpenStandardError(); se.Write(e, 0, e.Length); se.Flush();
            if (pullLocal != null && rc == 0) { File.WriteAllBytes(pullLocal, b); }
            return rc;
        }
    }
}
'@
    Add-Type -TypeDefinition $src -OutputAssembly $exe -OutputType ConsoleApplication -ErrorAction Stop
    Write-Output $exe
    exit 0
}

if (-not $Serve) { throw 'choose -Serve or -BuildShim' }
if ($Port -le 0) { throw '-Serve needs -Port' }
if ($Bundle -eq '') { $Bundle = $DEFAULT_BUNDLE }

# ---------------------------------------------------------------------------------------
# State. All in memory; nothing here touches the host disk after the bundle is read.
# ---------------------------------------------------------------------------------------
$script:Fs = $null
$script:Seq = 0
$script:Events = $null
$script:Faults = $null
$script:Dead = $false
$script:Absent = $false
$script:Pid = 1000
$script:Quit = $false
$script:LastEv = $null
$script:CmdCount = 0
$script:Df = $null
$script:Utf8 = New-Object System.Text.UTF8Encoding($false)

function Get-Sha {
    param([byte[]]$Bytes)
    $h = [System.Security.Cryptography.SHA256]::Create()
    try { $d = $h.ComputeHash($Bytes) } finally { $h.Dispose() }
    return (($d | ForEach-Object { $_.ToString('x2') }) -join '')
}

function Get-Parent {
    param([string]$Path)
    $i = $Path.LastIndexOf('/')
    if ($i -le 0) { return '/' }
    return $Path.Substring(0, $i)
}

function Set-RawFile {
    param([string]$Path, [byte[]]$Bytes, [string]$Mode = '0644')
    # Setup only: not logged, not subject to faults.
    $p = Get-Parent -Path $Path
    $parts = @($p.Split('/') | Where-Object { $_ -ne '' })
    $acc = ''
    foreach ($part in $parts) {
        $acc = $acc + '/' + $part
        if (-not $script:Fs.ContainsKey($acc)) { $script:Fs[$acc] = @{ Type = 'dir'; Bytes = $null; Mode = '0755' } }
    }
    $script:Fs[$Path] = @{ Type = 'file'; Bytes = $Bytes; Mode = $Mode }
}

function Reset-State {
    $script:Fs = New-Object 'System.Collections.Generic.Dictionary[string,object]' ([System.StringComparer]::Ordinal)
    $script:Seq = 0
    $script:Events = New-Object System.Collections.ArrayList
    $script:Faults = New-Object System.Collections.ArrayList
    $script:Dead = $false
    $script:Absent = $false
    $script:Pid = 1000
    $script:CmdCount = 0
    $script:Df = @{ vendor_avail = 51200; data_avail = 2048000; blackbox_avail = 512000; vendor_free_inodes = 20000 }
    foreach ($d in @('/vendor/natartos/mods', '/vendor/natartos/enabled', '/data/local/tmp', '/blackbox/system/sys_perf', '/tmp')) {
        Set-RawFile -Path ($d + '/.keep') -Bytes ([byte[]]@()) | Out-Null
        $script:Fs.Remove($d + '/.keep') | Out-Null
    }
    # The installed tree is the shipped bundle: the same bytes the host would push, so the
    # "old" tree is a real, internally consistent package and not a placeholder.
    $manifestPath = Join-Path -Path $Bundle -ChildPath 'manifest.json'
    $mbytes = [System.IO.File]::ReadAllBytes($manifestPath)
    $doc = [System.Text.Encoding]::UTF8.GetString($mbytes) | ConvertFrom-Json
    $entries = @($doc.loader) + @($doc.files) + @($doc.mods)
    foreach ($e in $entries) {
        $bytes = [System.IO.File]::ReadAllBytes((Join-Path -Path $Bundle -ChildPath ([string]$e.file)))
        Set-RawFile -Path ([string]$e.device_path) -Bytes $bytes -Mode ([string]$e.mode)
    }
    foreach ($m in @($doc.mods)) {
        if ($m.default) {
            $leaf = ([string]$m.device_path).Substring(([string]$m.device_path).LastIndexOf('/') + 1)
            Set-RawFile -Path ($ROOT_DIR + '/enabled/' + $leaf) -Bytes ([byte[]]@())
        }
    }
    Set-RawFile -Path ($ROOT_DIR + '/manifest.json') -Bytes $mbytes
    Set-RawFile -Path $BOOT_PATH -Bytes ([byte[]](0, 0, 0, 0))
    Set-RawFile -Path '/data/.natartos_status' -Bytes ($script:Utf8.GetBytes('healthy'))
    Set-RawFile -Path '/blackbox/system/sys_perf/emmc_index' -Bytes ($script:Utf8.GetBytes($MOCK_EMMC_INDEX + "`n"))
}

# ---------------------------------------------------------------------------------------
# Event log and fault gates
# ---------------------------------------------------------------------------------------
function Add-Event {
    param([string]$Kind, [string]$Verb, [string]$Text)
    $script:Seq = $script:Seq + 1
    $ev = [pscustomobject]@{ seq = $script:Seq; kind = $Kind; verb = $Verb; text = $Text; ok = $null; path = ''; bytes = 0; rc = $null; note = '' }
    $null = $script:Events.Add($ev)
    return $ev
}

function Test-Under {
    param([string]$Path, [string]$Prefix)
    if ($null -eq $Prefix -or $Prefix -eq '') { return $true }
    return ($Path -eq $Prefix -or $Path.StartsWith($Prefix.TrimEnd('/') + '/'))
}

function Get-FaultsNamed {
    param([string]$Name)
    return @($script:Faults | Where-Object { $_.name -eq $Name })
}

# Returns $null when the mutation may proceed, or an error string. Always logs one effect.
function Enter-Mutation {
    param([string]$Op, [string]$Path, [int]$Len = 0, [string]$Note = '')
    $ev = Add-Event -Kind 'effect' -Verb $Op -Text $Path
    $ev.path = $Path
    $ev.bytes = $Len
    $ev.note = $Note
    $script:LastEv = $ev
    foreach ($f in (Get-FaultsNamed -Name 'write-fails-after-N')) {
        if (Test-Under -Path $Path -Prefix $f.path) {
            $f.seen = $f.seen + 1
            if ($f.seen -gt $f.N) {
                $ev.ok = $false
                $ev.note = 'ENOSPC (injected write-fails-after-N)'
                return 'No space left on device'
            }
        }
    }
    $ev.ok = $true
    return $null
}

function Read-Bytes {
    # A read of a file, honouring read-back-mismatch. $null when the file is absent.
    param([string]$Path)
    if (-not $script:Fs.ContainsKey($Path) -or $script:Fs[$Path].Type -ne 'file') { return $null }
    $b = [byte[]]($script:Fs[$Path].Bytes.Clone())
    foreach ($f in (Get-FaultsNamed -Name 'read-back-mismatch')) {
        if ($f.remaining -gt 0 -and (Test-Under -Path $Path -Prefix $f.path)) {
            if ($f.skip -gt 0) { $f.skip = $f.skip - 1; continue }
            $f.remaining = $f.remaining - 1
            if ($b.Length -eq 0) { $b = [byte[]](1) } else { $b[0] = [byte]($b[0] -bxor 0xFF) }
            $ev = Add-Event -Kind 'fault' -Verb 'read-back-mismatch' -Text $Path
            $ev.note = 'returned flipped bytes'
            break
        }
    }
    return , $b
}

function Test-IsDir { param([string]$Path) return ($script:Fs.ContainsKey($Path) -and $script:Fs[$Path].Type -eq 'dir') }
function Test-Exists { param([string]$Path) return $script:Fs.ContainsKey($Path) }

# ---------------------------------------------------------------------------------------
# Filesystem primitives. Each returns $null on success or an error string.
# ---------------------------------------------------------------------------------------
function Invoke-FsWrite {
    param([string]$Path, [byte[]]$Bytes, [string]$Mode = '0644', [string]$Op = 'write')
    if (-not (Test-IsDir -Path (Get-Parent -Path $Path))) { return 'No such file or directory' }
    $err = Enter-Mutation -Op $Op -Path $Path -Len $Bytes.Length
    if ($null -ne $err) { return $err }
    $data = $Bytes
    foreach ($f in (Get-FaultsNamed -Name 'short-write')) {
        if ($f.remaining -gt 0 -and $Bytes.Length -gt 1 -and (Test-Under -Path $Path -Prefix $f.path)) {
            $f.remaining = $f.remaining - 1
            $keep = [int][Math]::Max(1, [Math]::Floor($Bytes.Length * $f.fraction))
            $data = [byte[]]($Bytes[0..($keep - 1)])
            $script:LastEv.note = 'short-write: stored ' + $keep + ' of ' + $Bytes.Length + ' bytes, reported success'
            break
        }
    }
    $script:Fs[$Path] = @{ Type = 'file'; Bytes = $data; Mode = $Mode }
    return $null
}

function Invoke-FsMkdirP {
    param([string]$Path)
    $parts = @($Path.Split('/') | Where-Object { $_ -ne '' })
    $acc = ''
    $missing = @()
    foreach ($part in $parts) {
        $acc = $acc + '/' + $part
        if (-not $script:Fs.ContainsKey($acc)) { $missing += $acc }
        elseif ($script:Fs[$acc].Type -ne 'dir') { return 'Not a directory' }
    }
    if ($missing.Count -eq 0) { return $null }
    $err = Enter-Mutation -Op 'mkdir' -Path $Path
    if ($null -ne $err) { return $err }
    foreach ($m in $missing) { $script:Fs[$m] = @{ Type = 'dir'; Bytes = $null; Mode = '0755' } }
    return $null
}

function Invoke-FsTouch {
    param([string]$Path)
    if (-not (Test-IsDir -Path (Get-Parent -Path $Path))) { return 'No such file or directory' }
    $err = Enter-Mutation -Op 'touch' -Path $Path
    if ($null -ne $err) { return $err }
    if (-not $script:Fs.ContainsKey($Path)) { $script:Fs[$Path] = @{ Type = 'file'; Bytes = [byte[]]@(); Mode = '0644' } }
    return $null
}

function Invoke-FsRm {
    param([string]$Path, [bool]$Recursive)
    if (-not $script:Fs.ContainsKey($Path)) { return $null }
    $op = 'rm'
    if ($Recursive) { $op = 'rm-rf' }
    $err = Enter-Mutation -Op $op -Path $Path
    if ($null -ne $err) { return $err }
    if ($Recursive) {
        $doomed = @($script:Fs.Keys | Where-Object { $_ -eq $Path -or $_.StartsWith($Path.TrimEnd('/') + '/') })
        foreach ($k in $doomed) { $null = $script:Fs.Remove($k) }
    }
    else { $null = $script:Fs.Remove($Path) }
    return $null
}

function Invoke-FsChmod {
    param([string]$Mode, [string]$Path)
    if (-not $script:Fs.ContainsKey($Path)) { return 'No such file or directory' }
    $err = Enter-Mutation -Op 'chmod' -Path $Path
    if ($null -ne $err) { return $err }
    $script:Fs[$Path].Mode = $Mode
    return $null
}

function Invoke-FsMv {
    param([string]$From, [string]$To)
    if (-not $script:Fs.ContainsKey($From)) { return 'No such file or directory' }
    if (-not (Test-IsDir -Path (Get-Parent -Path $To))) { return 'No such file or directory' }
    $err = Enter-Mutation -Op 'mv' -Path $To -Note ('from ' + $From)
    if ($null -ne $err) { return $err }
    $script:Fs[$To] = $script:Fs[$From]
    $null = $script:Fs.Remove($From)
    return $null
}

function Invoke-FsCp {
    param([string]$From, [string]$To)
    if (-not $script:Fs.ContainsKey($From) -or $script:Fs[$From].Type -ne 'file') { return 'No such file or directory' }
    $bytes = [byte[]]$script:Fs[$From].Bytes.Clone()
    return (Invoke-FsWrite -Path $To -Bytes $bytes -Mode $script:Fs[$From].Mode -Op 'cp')
}

# ---------------------------------------------------------------------------------------
# Shell. A table of recognised forms; anything else is rc 127 + an UNRECOGNISED event.
# ---------------------------------------------------------------------------------------
function New-Result { param([int]$Rc, [string]$Out = '', [string]$Err = '') return [pscustomobject]@{ Rc = $Rc; Out = $Out; Err = $Err } }

function Get-Prop {
    param([string]$Name)
    switch ($Name) {
        'ro.build.display.id'          { return $MOCK_DISPLAY_ID }
        'ro.build.version.incremental' { return $MOCK_INCREMENTAL }
        'ro.build.fingerprint'         { return $MOCK_FINGERPRINT }
        'ro.boot.slot_suffix'          { return $MOCK_SLOT }
        default                        { return '' }
    }
}

function Invoke-Atom {
    param([string]$Atom)
    $a = $Atom.Trim()
    $m = $null
    if ($a -match '^\[ ! -L (\S+) \]$') {
        if ($script:Fs.ContainsKey($Matches[1]) -and $script:Fs[$Matches[1]].Type -eq 'symlink') { return (New-Result 1) }
        return (New-Result 0)
    }
    if ($a -match '^\[ -([dfe]) (\S+) \]$') {
        $k = $Matches[1]; $p = $Matches[2]
        $ok = $false
        if ($k -eq 'e') { $ok = Test-Exists -Path $p }
        elseif ($k -eq 'd') { $ok = Test-IsDir -Path $p }
        else { $ok = ($script:Fs.ContainsKey($p) -and $script:Fs[$p].Type -eq 'file') }
        if ($ok) { return (New-Result 0) } else { return (New-Result 1) }
    }
    if ($a -eq 'sync') { $null = Add-Event -Kind 'sync' -Verb 'sync' -Text ''; return (New-Result 0) }
    if ($a -match '^mkdir -p (\S+)$') { $e = Invoke-FsMkdirP -Path $Matches[1]; if ($e) { return (New-Result 1 '' ('mkdir: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^touch (\S+)$') { $e = Invoke-FsTouch -Path $Matches[1]; if ($e) { return (New-Result 1 '' ('touch: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^chmod (\d+) (\S+)$') { $e = Invoke-FsChmod -Mode $Matches[1] -Path $Matches[2]; if ($e) { return (New-Result 1 '' ('chmod: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^mv -f (\S+) (\S+)$') { $e = Invoke-FsMv -From $Matches[1] -To $Matches[2]; if ($e) { return (New-Result 1 '' ('mv: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^cp -f (\S+) (\S+)$') { $e = Invoke-FsCp -From $Matches[1] -To $Matches[2]; if ($e) { return (New-Result 1 '' ('cp: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^rm -f (\S+)$') { $e = Invoke-FsRm -Path $Matches[1] -Recursive $false; if ($e) { return (New-Result 1 '' ('rm: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^rm -rf (\S+)$') { $e = Invoke-FsRm -Path $Matches[1] -Recursive $true; if ($e) { return (New-Result 1 '' ('rm: ' + $e)) }; return (New-Result 0) }
    if ($a -match '^printf ''\\000\\000\\000\\000'' > (\S+)$') {
        $e = Invoke-FsWrite -Path $Matches[1] -Bytes ([byte[]](0, 0, 0, 0))
        if ($e) { return (New-Result 1 '' ('sh: ' + $e)) }
        return (New-Result 0)
    }
    if ($a -match '^printf ''%s'' ''([^'']*)'' > (\S+)$') {
        $e = Invoke-FsWrite -Path $Matches[2] -Bytes ($script:Utf8.GetBytes($Matches[1]))
        if ($e) { return (New-Result 1 '' ('sh: ' + $e)) }
        return (New-Result 0)
    }
    if ($a -match '^setsid sh (\S+) </dev/null >(\S+) 2>&1 &$') {
        $log = $Matches[2]
        $e = Invoke-FsWrite -Path $log -Bytes ([byte[]]@())
        if ($e) { return (New-Result 1 '' ('sh: ' + $e)) }
        # inject-once.sh:21 blocks the launch while the safe flag exists. MOCK model only.
        if (-not (Test-Exists -Path $DISABLED_PATH)) { $script:Pid = $script:Pid + 1 }
        return (New-Result 0)
    }
    return $null
}

function Invoke-Chain {
    param([string]$Script)
    $atoms = @($Script -split ' && ')
    $last = $null
    foreach ($atom in $atoms) {
        $r = Invoke-Atom -Atom $atom
        if ($null -eq $r) { return $null }
        $last = $r
        if ($r.Rc -ne 0) { return $r }
    }
    return $last
}

function Format-Df {
    param([string]$Path)
    # returns @{fs; total; avail; mount}
    if ($Path -eq '/vendor/natartos' -or $Path -eq '/vendor') { return @{ fs = '/dev/block/mock-vendor'; total = 262144; avail = $script:Df.vendor_avail; mount = '/vendor' } }
    if ($Path -eq '/blackbox') { return @{ fs = '/dev/block/mock-blackbox'; total = 1048576; avail = $script:Df.blackbox_avail; mount = '/blackbox' } }
    if ($Path -eq '/tmp') { return @{ fs = 'tmpfs'; total = 65536; avail = 65000; mount = '/tmp' } }
    return @{ fs = '/dev/block/mock-data'; total = 4194304; avail = $script:Df.data_avail; mount = '/data' }
}

function Invoke-Special {
    param([string]$S)
    $sb = New-Object System.Text.StringBuilder
    if ($S -eq 'id -u') { return (New-Result 0 "0`n") }
    if ($S -eq 'getenforce') { return (New-Result 0 "Enforcing`n") }
    if ($S -match '^getprop (\S+)$') { return (New-Result 0 ((Get-Prop -Name $Matches[1]) + "`n")) }
    if ($S -match '^for p in ([\w\. ]+); do printf ''%s=%s\\n'' \$p "\$\(getprop \$p 2>/dev/null\)"; done; true$') {
        foreach ($p in ($Matches[1] -split ' ')) { [void]$sb.Append($p + '=' + (Get-Prop -Name $p) + "`n") }
        return (New-Result 0 $sb.ToString())
    }
    if ($S -match '^if \[ -([ed]) (\S+) \]; then printf 1; else printf 0; fi$') {
        $ok = $false
        if ($Matches[1] -eq 'e') { $ok = Test-Exists -Path $Matches[2] } else { $ok = Test-IsDir -Path $Matches[2] }
        if ($ok) { return (New-Result 0 '1') } else { return (New-Result 0 '0') }
    }
    if ($S -match '^for f in /vendor/natartos/mods/\*\.so; do \[ ! -f "\$f" \] \|\| printf ''%s\\n'' "\$f"; done; true$') {
        foreach ($k in (@($script:Fs.Keys | Where-Object { $_ -like '/vendor/natartos/mods/*.so' } | Sort-Object))) { [void]$sb.Append($k + "`n") }
        return (New-Result 0 $sb.ToString())
    }
    if ($S -match '^pidof dji_glasses( 2>/dev/null \|\| true)?$') { return (New-Result 0 ([string]$script:Pid + "`n")) }
    if ($S -match '^cat (/\S+?)( 2>/dev/null)?$') {
        $b = Read-Bytes -Path $Matches[1]
        if ($null -eq $b) { if ($Matches[2]) { return (New-Result 0 '') }; return (New-Result 1 '' ('cat: ' + $Matches[1] + ': No such file or directory')) }
        return (New-Result 0 ([System.Text.Encoding]::UTF8.GetString($b)))
    }
    # exec probes. The Rust one answers RAN=<n>; preflight.ps1 still uses the retired bare form.
    if ($S -match '^umask 077; p=(\S+); trap ''rm -f "\$p"'' EXIT HUP INT TERM; if \(set -C; printf ''#!/system/bin/sh\\nexit 0\\n'' > "\$p"\); then chmod 700 "\$p" && "\$p"; r=\$\?; rm -f "\$p"; printf ''RAN=%s'' "\$r"; else printf ''NO_SCRIPT''; fi$') {
        $p = $Matches[1]
        $e = Invoke-FsWrite -Path $p -Bytes ($script:Utf8.GetBytes("#!/system/bin/sh`nexit 0`n")) -Mode '0600'
        if ($e) { $null = Invoke-FsRm -Path $p -Recursive $false; return (New-Result 0 'NO_SCRIPT') }
        $null = Invoke-FsChmod -Mode '700' -Path $p
        $null = Invoke-FsRm -Path $p -Recursive $false
        return (New-Result 0 'RAN=0')
    }
    if ($S -match '^umask 077; p=(\S+); if \(set -C; printf ''#!/system/bin/sh\\nexit 0\\n'' > \$p\); then chmod 700 \$p && \$p; r=\$\?; rm -f \$p; printf ''%s'' \$r; else printf 125; fi$') {
        $p = $Matches[1]
        $e = Invoke-FsWrite -Path $p -Bytes ($script:Utf8.GetBytes("#!/system/bin/sh`nexit 0`n")) -Mode '0600'
        if ($e) { $null = Invoke-FsRm -Path $p -Recursive $false; return (New-Result 0 '125') }
        $null = Invoke-FsChmod -Mode '700' -Path $p
        $null = Invoke-FsRm -Path $p -Recursive $false
        return (New-Result 0 '0')
    }
    # backup.rs backup_steps()[1]: hash the source, copy, hash the copy, print one ITEM line.
    if ($S -match '^(if \[ -e \S+ \]; then b=.*fi;\s*)+$') {
        $item = 'if \[ -e (\S+) \]; then b=\$\(sha256sum \1 \| cut -d'' '' -f1\); cp -f \1 (\S+) && sync && a=\$\(sha256sum \2 \| cut -d'' '' -f1\) && printf ''ITEM (\S+) 1 %s %s\\n'' "\$b" "\$a"; else printf ''ITEM \3 0 - -\\n''; fi;\s*'
        $ms = [regex]::Matches($S, $item)
        $consumed = 0
        foreach ($mm in $ms) { $consumed += $mm.Length }
        if ($ms.Count -gt 0 -and $consumed -eq $S.Length) {
            $rc = 0
            foreach ($mm in $ms) {
                $src = $mm.Groups[1].Value; $dst = $mm.Groups[2].Value; $name = $mm.Groups[3].Value
                if (Test-Exists -Path $src) {
                    $sb1 = Read-Bytes -Path $src
                    $b = Get-Sha -Bytes $sb1
                    $e = Invoke-FsCp -From $src -To $dst
                    if ($e) { $rc = 1; continue }
                    $null = Add-Event -Kind 'sync' -Verb 'sync' -Text ''
                    $cb = Read-Bytes -Path $dst
                    $a = Get-Sha -Bytes $cb
                    [void]$sb.Append('ITEM ' + $name + ' 1 ' + $b + ' ' + $a + "`n")
                    $rc = 0
                }
                else { [void]$sb.Append('ITEM ' + $name + " 0 - -`n"); $rc = 0 }
            }
            return (New-Result $rc $sb.ToString())
        }
    }
    # backup.rs backup_steps()[2]: listings and the two state files, read only.
    if ($S -match '^for f in /vendor/natartos/mods/\*\.so; do \[ -f "\$f" \] \|\| continue; ' -and $S -match "printf 'MANIFEST %s") {
        foreach ($k in (@($script:Fs.Keys | Where-Object { $_ -like '/vendor/natartos/mods/*.so' } | Sort-Object))) { [void]$sb.Append('MOD ' + (Get-Sha -Bytes $script:Fs[$k].Bytes) + ' ' + $k + "`n") }
        foreach ($k in (@($script:Fs.Keys | Where-Object { $_ -like '/vendor/natartos/enabled/*' -and $script:Fs[$_].Type -eq 'file' } | Sort-Object))) { [void]$sb.Append('ENABLED ' + (Get-Sha -Bytes $script:Fs[$k].Bytes) + ' ' + $k + "`n") }
        if (Test-Exists -Path $DISABLED_PATH) { [void]$sb.Append("FLAG 1`n") } else { [void]$sb.Append("FLAG 0`n") }
        if (Test-Exists -Path $BOOT_PATH) {
            $hex = (($script:Fs[$BOOT_PATH].Bytes | ForEach-Object { $_.ToString('x2') }) -join '')
            [void]$sb.Append('BOOT ' + $hex + "`n")
        }
        else { [void]$sb.Append("BOOT absent`n") }
        if (Test-Exists -Path ($ROOT_DIR + '/manifest.json')) { [void]$sb.Append('MANIFEST ' + (Get-Sha -Bytes $script:Fs[$ROOT_DIR + '/manifest.json'].Bytes) + "`n") }
        else { [void]$sb.Append("MANIFEST absent`n") }
        return (New-Result 0 $sb.ToString())
    }
    # backup.rs restore_steps() verify step.
    if ($S -match '^(a=\$\(sha256sum \S+ \| cut -d'' '' -f1\); printf ''VERIFY \S+ %s %s\\n'' \S+ "\$a"; \[ "\$a" = \S+ \] \|\| exit 3;|\[ ! -e \S+ \] \|\| exit 3; printf ''VERIFY \S+ absent\\n'';)(\s*(a=|\[ ! -e ).*)?$') {
        $pp = 'a=\$\(sha256sum (\S+) \| cut -d'' '' -f1\); printf ''VERIFY (\S+) %s %s\\n'' (\S+) "\$a"; \[ "\$a" = (\S+) \] \|\| exit 3;|\[ ! -e (\S+) \] \|\| exit 3; printf ''VERIFY (\S+) absent\\n'';'
        $consumed = 0
        $ms = [regex]::Matches($S, $pp)
        foreach ($mm in $ms) {
            $consumed += $mm.Length
            if ($mm.Groups[1].Success) {
                $b = Read-Bytes -Path $mm.Groups[1].Value
                $a = ''
                if ($null -ne $b) { $a = Get-Sha -Bytes $b }
                [void]$sb.Append('VERIFY ' + $mm.Groups[2].Value + ' ' + $mm.Groups[3].Value + ' ' + $a + "`n")
                if ($a -ne $mm.Groups[4].Value) { return (New-Result 3 $sb.ToString()) }
            }
            else {
                if (Test-Exists -Path $mm.Groups[5].Value) { return (New-Result 3 $sb.ToString()) }
                [void]$sb.Append('VERIFY ' + $mm.Groups[6].Value + " absent`n")
            }
        }
        return (New-Result 0 $sb.ToString())
    }
    # preflight.ps1 row 4 (legacy df), row 8 (per-path df and df -i), tree listing, rows 5 and 9.
    if ($S -match '^df -k /vendor/natartos /data/local/tmp /blackbox /tmp 2>/dev/null \| awk ') {
        foreach ($p in @('/vendor/natartos', '/data/local/tmp', '/blackbox', '/tmp')) {
            $d = Format-Df -Path $p
            [void]$sb.Append(([string]$d.fs).PadRight(28) + ' total_kb=' + ([string]$d.total).PadRight(10) + ' avail_kb=' + ([string]$d.avail).PadRight(10) + ' mount=' + $d.mount + "`n")
        }
        return (New-Result 0 $sb.ToString())
    }
    if ($S -match '^for p in /vendor/natartos /vendor /data /data/local/tmp /blackbox; do df -k "\$p" ') {
        foreach ($p in @('/vendor/natartos', '/vendor', '/data', '/data/local/tmp', '/blackbox')) {
            $d = Format-Df -Path $p
            [void]$sb.Append('path=' + $p + ' total_kb=' + $d.total + ' avail_kb=' + $d.avail + ' fs=' + $d.fs + ' mount=' + $d.mount + "`n")
        }
        foreach ($p in @('/vendor/natartos', '/vendor', '/data', '/data/local/tmp', '/blackbox')) {
            $d = Format-Df -Path $p
            $free = 400000
            if ($d.mount -eq '/vendor') { $free = $script:Df.vendor_free_inodes }
            [void]$sb.Append('inodepath=' + $p + ' total_inodes=500000 free_inodes=' + $free + ' fs=' + $d.fs + ' mount=' + $d.mount + "`n")
        }
        return (New-Result 0 $sb.ToString())
    }
    if ($S -match '^for p in (\S+) (\S+) (\S+); do if \[ -e \$p \]; then printf ''%s=1\\n'' \$p; else printf ''%s=0\\n'' \$p; fi; done; printf ''entries=%s\\n'' \$\(ls /vendor/natartos 2>/dev/null \| wc -l\); true$') {
        foreach ($i in 1..3) { $p = $Matches[$i]; if (Test-Exists -Path $p) { [void]$sb.Append($p + "=1`n") } else { [void]$sb.Append($p + "=0`n") } }
        $n = @($script:Fs.Keys | Where-Object { $_.StartsWith($ROOT_DIR + '/') -and $_.IndexOf('/', $ROOT_DIR.Length + 1) -lt 0 }).Count
        [void]$sb.Append('entries=' + $n + "`n")
        return (New-Result 0 $sb.ToString())
    }
    if ($S -match '^f=\$\(cat /blackbox/system/sys_perf/emmc_index 2>/dev/null\); printf ''%s\\n'' \$f; ls -d /blackbox/system/sys_perf/cur_flight_is_\* 2>/dev/null; true$') {
        $b = Read-Bytes -Path '/blackbox/system/sys_perf/emmc_index'
        if ($null -ne $b) { [void]$sb.Append(([System.Text.Encoding]::UTF8.GetString($b)).Trim() + "`n") }
        foreach ($k in (@($script:Fs.Keys | Where-Object { $_ -like '/blackbox/system/sys_perf/cur_flight_is_*' }))) { [void]$sb.Append($k + "`n") }
        return (New-Result 0 $sb.ToString())
    }
    return $null
}

function Invoke-Script {
    param([string]$Script)
    $s = $Script.Trim()
    $r = Invoke-Special -S $s
    if ($null -ne $r) { return $r }
    $r = Invoke-Chain -Script $s
    if ($null -ne $r) { return $r }
    $ev = Add-Event -Kind 'unrecognised' -Verb 'shell' -Text $s
    $ev.ok = $false
    return (New-Result 127 '' ('sh: UNRECOGNISED command form (mock-device.ps1): ' + $s))
}

# ---------------------------------------------------------------------------------------
# Request handling
# ---------------------------------------------------------------------------------------
function New-Reply {
    param([int]$Rc, [string]$Out = '', [string]$Err = '', [byte[]]$Blob = $null)
    if ($null -eq $Blob) { $Blob = [byte[]]@() }
    return [pscustomobject]@{ Rc = $Rc; Out = $script:Utf8.GetBytes($Out); Err = $script:Utf8.GetBytes($Err); Blob = $Blob }
}

function Test-FaultTrigger {
    # Applies nonzero-exit and device-dies faults to a request. Returns a reply or $null.
    param([string]$Text, [string]$When)
    foreach ($f in (Get-FaultsNamed -Name 'device-dies-mid-transaction')) {
        if ($f.fired -or $f.when -ne $When) { continue }
        $match = $true
        if ($f.pattern -ne '') { $match = ($Text -match $f.pattern) }
        if ($match) {
            $f.seen = $f.seen + 1
            if ($f.seen -ge $f.after) {
                $f.fired = $true
                $script:Dead = $true
                $ev = Add-Event -Kind 'fault' -Verb 'device-dies-mid-transaction' -Text $Text
                $ev.note = 'link dropped ' + $When + ' this command takes effect'
                return (New-Reply 1 '' 'error: device offline')
            }
        }
    }
    return $null
}

function Invoke-ShellRequest {
    param([string]$Raw)
    $text = $Raw
    $wrapped = $false
    $rx = '(?s)^\( (?<s>.*?)\s*\); r=\$\?; printf ''\\n__GOGGLESCTL_EXIT=%s\\n'' "?\$r"?$'
    if ($Raw -match $rx) { $text = $Matches['s']; $wrapped = $true }
    $dead = Test-FaultTrigger -Text $text -When 'before'
    if ($null -ne $dead) { return @{ Reply = $dead; Text = $text } }
    foreach ($f in (Get-FaultsNamed -Name 'nonzero-exit')) {
        if ($f.remaining -gt 0 -and ($text -match $f.pattern)) {
            $f.remaining = $f.remaining - 1
            $ev = Add-Event -Kind 'fault' -Verb 'nonzero-exit' -Text $text
            $ev.note = 'exited ' + $f.rc + ' without effect'
            $res = New-Result $f.rc '' 'mock: injected nonzero exit'
            return @{ Reply = (New-Reply 0 ($(if ($wrapped) { "`n__GOGGLESCTL_EXIT=" + $f.rc + "`n" } else { '' })) $res.Err); Text = $text; Rc = $f.rc }
        }
    }
    $res = Invoke-Script -Script $text
    $dead = Test-FaultTrigger -Text $text -When 'after'
    if ($null -ne $dead) { return @{ Reply = $dead; Text = $text; Rc = $res.Rc } }
    if ($wrapped) {
        return @{ Reply = (New-Reply 0 ($res.Out + "`n__GOGGLESCTL_EXIT=" + $res.Rc + "`n") $res.Err); Text = $text; Rc = $res.Rc }
    }
    return @{ Reply = (New-Reply $res.Rc $res.Out $res.Err); Text = $text; Rc = $res.Rc }
}

function Invoke-Control {
    param([string[]]$A, [byte[]]$Blob)
    $sub = $A[1]
    switch ($sub) {
        'reset'        { Reset-State; return (New-Reply 0 'ok') }
        'log'          { return (New-Reply 0 (ConvertTo-Json -InputObject @($script:Events) -Depth 4 -Compress)) }
        'readout' {
            $rows = @()
            foreach ($k in ($script:Fs.Keys | Sort-Object)) {
                $e = $script:Fs[$k]
                $sha = ''; $len = 0
                if ($e.Type -eq 'file') { $sha = Get-Sha -Bytes $e.Bytes; $len = $e.Bytes.Length }
                $rows += [pscustomobject]@{ path = $k; type = $e.Type; size = $len; sha256 = $sha; mode = $e.Mode }
            }
            $o = [pscustomobject]@{ dead = $script:Dead; absent = $script:Absent; pid = $script:Pid; files = $rows }
            return (New-Reply 0 (ConvertTo-Json -InputObject $o -Depth 4 -Compress))
        }
        'mark' {
            $ev = Add-Event -Kind 'mark' -Verb 'mark' -Text $A[2]
            return (New-Reply 0 ([string]$ev.seq))
        }
        'fault' {
            $j = $A[2] | ConvertFrom-Json
            $name = [string]$j.name
            $known = @('write-fails-after-N', 'short-write', 'nonzero-exit', 'read-back-mismatch', 'device-dies-mid-transaction')
            if ($known -notcontains $name) { return (New-Reply 2 '' ('unknown fault ' + $name)) }
            $f = [pscustomobject]@{
                name = $name; N = 0; path = ''; pattern = ''; rc = 1; remaining = 1; fraction = 0.5
                seen = 0; after = 1; when = 'after'; fired = $false; skip = 0
            }
            foreach ($prop in @('N', 'path', 'pattern', 'rc', 'remaining', 'fraction', 'after', 'when', 'skip')) {
                if ($null -ne $j.PSObject.Properties[$prop]) { $f.$prop = $j.$prop }
            }
            if ($null -ne $j.PSObject.Properties['count']) { $f.remaining = [int]$j.count }
            $null = $script:Faults.Add($f)
            $ev = Add-Event -Kind 'ctl' -Verb 'fault-armed' -Text $name
            $ev.note = $A[2]
            return (New-Reply 0 'ok')
        }
        'clear-faults' { $script:Faults.Clear(); return (New-Reply 0 'ok') }
        'mode'         { $script:Absent = ($A[2] -eq 'absent'); return (New-Reply 0 'ok') }
        'revive'       { $script:Dead = $false; $ev = Add-Event -Kind 'ctl' -Verb 'revive' -Text 'link restored, filesystem untouched'; return (New-Reply 0 'ok') }
        'df' {
            $j = $A[2] | ConvertFrom-Json
            foreach ($prop in $j.PSObject.Properties) { $script:Df[$prop.Name] = [int64]$prop.Value }
            return (New-Reply 0 'ok')
        }
        'set-file' { Set-RawFile -Path $A[2] -Bytes $Blob -Mode $A[3]; return (New-Reply 0 'ok') }
        'rm' {
            # Setup only, like set-file: not logged, not subject to faults.
            $doomed = @($script:Fs.Keys | Where-Object { $_ -eq $A[2] -or $_.StartsWith($A[2].TrimEnd('/') + '/') })
            foreach ($k in $doomed) { $null = $script:Fs.Remove($k) }
            return (New-Reply 0 'ok')
        }
        'quit'         { $script:Quit = $true; return (New-Reply 0 'bye') }
        default        { return (New-Reply 2 '' ('unknown control ' + $sub)) }
    }
}

function Invoke-Request {
    param([string[]]$A, [byte[]]$Blob)
    if ($A.Count -gt 0 -and $A[0] -eq '__ctl') { return (Invoke-Control -A $A -Blob $Blob) }
    $serial = $null
    $rest = @($A)
    if ($rest.Count -ge 2 -and $rest[0] -eq '-s') { $serial = $rest[1]; $rest = @($rest[2..($rest.Count - 1)]) }
    $verb = ''
    if ($rest.Count -gt 0) { $verb = $rest[0] }
    $args2 = @()
    if ($rest.Count -gt 1) { $args2 = @($rest[1..($rest.Count - 1)]) }
    $text = $verb + ' ' + ($args2 -join ' ')
    $ev = Add-Event -Kind 'cmd' -Verb $verb -Text $text.Trim()
    if ($verb -eq 'version') { $ev.rc = 0; return (New-Reply 0 "Android Debug Bridge version 1.0.41`nVersion mock-device (g3workbench)`n") }
    if ($verb -eq 'devices') {
        $ev.rc = 0
        if ($script:Absent -or $script:Dead) { return (New-Reply 0 "List of devices attached`n`n") }
        return (New-Reply 0 ("List of devices attached`n" + $MOCK_SERIAL + "`tdevice`n`n"))
    }
    if ($script:Absent) { $ev.rc = 1; $ev.note = 'absent'; return (New-Reply 1 '' 'adb.exe: no devices/emulators found') }
    if ($script:Dead) { $ev.rc = 1; $ev.note = 'dead'; return (New-Reply 1 '' 'error: device offline') }
    if ($null -ne $serial -and $serial -ne $MOCK_SERIAL) { $ev.rc = 1; return (New-Reply 1 '' ("error: device '" + $serial + "' not found")) }
    $script:CmdCount = $script:CmdCount + 1
    switch ($verb) {
        'shell' {
            $out = Invoke-ShellRequest -Raw ($args2 -join ' ')
            $ev.text = 'shell ' + $out.Text
            $ev.rc = $out.Rc
            return $out.Reply
        }
        'exec-out' {
            $dead = Test-FaultTrigger -Text $text.Trim() -When 'before'
            if ($null -ne $dead) { $ev.rc = 1; return $dead }
            if ($args2.Count -eq 2 -and $args2[0] -eq 'cat') {
                # Raw bytes, not text: the bootcount is binary.
                $b = Read-Bytes -Path $args2[1]
                if ($null -eq $b) { $ev.rc = 1; return (New-Reply 1 '' ('cat: ' + $args2[1] + ': No such file or directory')) }
                $ev.rc = 0
                return [pscustomobject]@{ Rc = 0; Out = [byte[]]$b; Err = [byte[]]@(); Blob = [byte[]]@() }
            }
            $ev.kind = 'unrecognised'; $ev.rc = 127
            return (New-Reply 127 '' ('exec-out: UNRECOGNISED form ' + $text))
        }
        'push-blob' {
            $remote = $args2[0]
            $ev.path = $remote
            $dead = Test-FaultTrigger -Text ('push ' + $remote) -When 'before'
            if ($null -ne $dead) { $ev.rc = 1; return $dead }
            $e = Invoke-FsWrite -Path $remote -Bytes $Blob -Mode '0644' -Op 'push'
            $dead = Test-FaultTrigger -Text ('push ' + $remote) -When 'after'
            if ($null -ne $dead) { $ev.rc = 1; return $dead }
            if ($e) { $ev.rc = 1; return (New-Reply 1 '' ('adb: error: failed to copy to ' + $remote + ': ' + $e)) }
            $ev.rc = 0
            return (New-Reply 0 ($remote + ': 1 file pushed.'))
        }
        'pull' {
            $remote = $args2[0]
            $ev.path = $remote
            $dead = Test-FaultTrigger -Text ('pull ' + $remote) -When 'before'
            if ($null -ne $dead) { $ev.rc = 1; return $dead }
            $b = Read-Bytes -Path $remote
            if ($null -eq $b) { $ev.rc = 1; return (New-Reply 1 '' ('adb: error: remote object ' + $remote + ' does not exist')) }
            $ev.rc = 0
            return (New-Reply 0 '' '' $b)
        }
        default {
            $ev.kind = 'unrecognised'; $ev.rc = 127
            return (New-Reply 127 '' ('adb: UNRECOGNISED verb ' + $verb))
        }
    }
}

# ---------------------------------------------------------------------------------------
# Server loop
# ---------------------------------------------------------------------------------------
Reset-State
$listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, $Port)
$listener.Start()
try {
    while (-not $script:Quit) {
        $client = $listener.AcceptTcpClient()
        try {
            $ns = $client.GetStream()
            $r = New-Object System.IO.BinaryReader($ns)
            $w = New-Object System.IO.BinaryWriter($ns)
            $argc = $r.ReadInt32()
            $argv = New-Object 'System.Collections.Generic.List[string]'
            for ($i = 0; $i -lt $argc; $i++) { $len = $r.ReadInt32(); $argv.Add($script:Utf8.GetString($r.ReadBytes($len))) }
            $blob = [byte[]]$r.ReadBytes($r.ReadInt32())
            try { $reply = Invoke-Request -A $argv.ToArray() -Blob $blob }
            catch { $reply = New-Reply 99 '' ('mock-device internal error: ' + $_.Exception.Message + ' at ' + $_.InvocationInfo.PositionMessage) }
            $w.Write([int32]$reply.Rc)
            $w.Write([int32]$reply.Out.Length); $w.Write([byte[]]$reply.Out)
            $w.Write([int32]$reply.Err.Length); $w.Write([byte[]]$reply.Err)
            $w.Write([int32]$reply.Blob.Length); $w.Write([byte[]]$reply.Blob)
            $w.Flush()
        }
        catch { [Console]::Error.WriteLine('mock-device connection error: ' + $_.Exception.Message) }
        finally { $client.Close() }
    }
}
finally { $listener.Stop() }
