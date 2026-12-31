# Tests install/install.ps1 the way people run it ("irm ... | iex") against a local web server.
# Never touches the user's PATH or %LOCALAPPDATA%: everything happens in a temporary folder.
#   powershell -NoProfile -File install\test-install.ps1 -Exe target\release\weavr.exe
# weavr-core.exe, the local service, is taken from the same folder.
# Needs Python (for its built-in web server). Uses .NET for zips and hashes, like the
# installer, so it also works when PowerShell 7 starts Windows PowerShell 5.1.
param([Parameter(Mandatory = $true)][string]$Exe)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Join-Path ([IO.Path]::GetTempPath()) ("weavr-install-test-" + [Guid]::NewGuid().ToString("N"))
$serve = Join-Path $root "serve"
$installDir = Join-Path $root "bin"
$weavrHome = Join-Path $root "home"
$coreExe = Join-Path (Split-Path -Parent (Resolve-Path $Exe)) "weavr-core.exe"
if (-not (Test-Path $coreExe)) { throw "weavr-core.exe is not next to $Exe" }
$failures = 0

function Get-Sha256($path) {
    $stream = [IO.File]::OpenRead($path)
    try { -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
}

# A release: the zip under files/ and its manifest <name>.json.
function Write-Release($name, $sha256, $url, [switch]$WithoutCore) {
    $files = Join-Path $serve "releases\files"
    New-Item -ItemType Directory -Force $files | Out-Null
    $stage = Join-Path $root "stage-$name"
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item $Exe (Join-Path $stage "weavr.exe")
    # Later ones hold weavr-core and the licences (ci/notices.py), too.
    if (-not $WithoutCore) {
        Copy-Item $coreExe (Join-Path $stage "weavr-core.exe")
        Copy-Item (Join-Path $PSScriptRoot "..\LICENSE") (Join-Path $stage "LICENSE")
        Set-Content -Path (Join-Path $stage "THIRD-PARTY-NOTICES") -Value "a licence"
    }
    $zip = Join-Path $files "weavr-$name-windows-x86_64.zip"
    if (Test-Path $zip) { Remove-Item $zip }
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip)
    if (-not $sha256) { $sha256 = Get-Sha256 $zip }
    if (-not $url) { $url = "$script:base/releases/files/weavr-$name-windows-x86_64.zip" }
    $manifest = @{ version = "0.1.0"; commit = "test"; targets = @{ "windows-x86_64" = @{ version = "0.1.0-$name"; url = $url; sha256 = $sha256 } } }
    $manifest | ConvertTo-Json -Depth 5 | Set-Content -Path (Join-Path $serve "releases\$name.json") -Encoding ascii
    # GitHub's half: the same SHA-256 under the tag of that version.
    Set-AtGithub $name "$sha256  weavr-0.1.0-$name-windows-x86_64.zip"
}

function Set-AtGithub($name, $text) {
    $there = Join-Path $serve "releases\github\weavr-dev\weavr\releases\download\v0.1.0-$name"
    New-Item -ItemType Directory -Force $there | Out-Null
    Set-Content -Path (Join-Path $there "SHA256SUMS") -Value $text -Encoding ascii
    if (-not $text) { Remove-Item (Join-Path $there "SHA256SUMS") }
}

function Invoke-Installer($vars, $before) {
    # A fresh PowerShell, like a person's window, running the script the way "irm | iex" does.
    $set = ($vars.GetEnumerator() | ForEach-Object { "`$env:$($_.Key) = '$($_.Value)'" }) -join "; "
    # The installer reports failures on the error stream; here that is output, not a stop.
    $saved = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $out = & powershell.exe -NoProfile -Command "$set; $before; irm $script:base/install.ps1 | iex" 2>&1 | Out-String
    } finally {
        $ErrorActionPreference = $saved
    }
    return $out
}

# weavr as a person runs it, with the test's own state.
function Invoke-Weavr([string[]]$words) {
    $saved = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $env:WEAVR_HOME = $weavrHome
    try { return (& (Join-Path $installDir "weavr.exe") @words 2>&1 | Out-String) }
    finally { Remove-Item Env:WEAVR_HOME; $ErrorActionPreference = $saved }
}

function Check($name, $ok, $detail) {
    if ($ok) { Write-Host "PASS $name" } else { Write-Host "FAIL $name`n$detail"; $script:failures++ }
}

$port = Get-Random -Minimum 20000 -Maximum 40000
$script:base = "http://127.0.0.1:$port"
New-Item -ItemType Directory -Force $serve | Out-Null
Copy-Item (Join-Path $PSScriptRoot "install.ps1") (Join-Path $serve "install.ps1")
Write-Release "latest" $null $null
Write-Release "9.9.9" ("0" * 64) $null
# What the site offers is whole by its own list, but GitHub knows another file, or none.
Write-Release "9.9.4" $null $null
Set-AtGithub "9.9.4" "$("3" * 64)  weavr-0.1.0-9.9.4-windows-x86_64.zip"
Write-Release "9.9.3" $null $null
Set-AtGithub "9.9.3" ""
Write-Release "9.9.2" $null $null
Set-AtGithub "9.9.2" "$("4" * 64)  weavr-0.1.0-9.9.2-other.zip"
# A network that blocks GitHub answers with a page of its own.
Write-Release "9.9.1" $null $null
Set-AtGithub "9.9.1" "<html>blocked</html>"
Write-Release "9.9.8" $null "http://example.com/weavr.zip"
Write-Release "0.0.1" $null $null -WithoutCore
# The files are elsewhere, as at GitHub: once behind a forwarding, and once nobody answers there.
Write-Release "9.9.7" $null "$base/releases/elsewhere/weavr-9.9.7-windows-x86_64.zip"
Write-Release "9.9.6" $null "$base/releases/nowhere/weavr-9.9.6-windows-x86_64.zip"
Write-Release "9.9.5" ("0" * 64) "$base/releases/nowhere/weavr-9.9.5-windows-x86_64.zip"
[IO.File]::WriteAllText("$root\server.py", @'
import functools, http.server, sys


class Files(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if not self.path.startswith("/releases/elsewhere/"):
            return super().do_GET()
        self.send_response(302)
        self.send_header("Location", self.path.replace("/elsewhere/", "/files/"))
        self.end_headers()


http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), functools.partial(Files, directory=sys.argv[2])).serve_forever()
'@)

$server = Start-Process -FilePath python -ArgumentList @("`"$root\server.py`"", $port, "`"$serve`"") -PassThru -WindowStyle Hidden
$daemon = $null
try {
    # Until it answers: on a busy machine Python takes longer to start than any fixed pause.
    $deadline = (Get-Date).AddSeconds(60)
    while ($true) {
        try { $null = Invoke-WebRequest -UseBasicParsing -TimeoutSec 5 "$base/install.ps1"; break } catch {
            if ($server.HasExited) { throw "the test's web server ended with code $($server.ExitCode)" }
            if ((Get-Date) -gt $deadline) { throw "the test's web server does not answer: $_" }
            Start-Sleep -Milliseconds 200
        }
    }
    $common = @{ WEAVR_RELEASES_URL = "$base/releases"; WEAVR_INSTALL_DIR = $installDir; WEAVR_NO_MODIFY_PATH = "1" }
    $exePath = Join-Path $installDir "weavr.exe"

    $out = Invoke-Installer $common
    $corePath = Join-Path $installDir "weavr-core.exe"
    Check "fresh install" ((Test-Path $exePath) -and (Test-Path $corePath) -and $out -match "weavr \d+\.\d+\.\d+") $out
    $more = @(Get-ChildItem -Force $installDir | Where-Object { "weavr.exe", "weavr-core.exe" -notcontains $_.Name })
    Check "nothing but the two programs is put there" ($more.Count -eq 0) "$more"
    # Said before anything changes: where it goes, and that new versions come by themselves.
    $before = ($out -split "installed weavr|kuruldu")[0]
    Check "it is said beforehand that new versions come, and how to turn that off" ($before -match "weavr update --off" -and $before -notmatch "PATH") $out
    Check "and nothing was turned off that nobody asked for" (-not (Test-Path (Join-Path $weavrHome "update.json")))

    # Update while the installed weavr runs as a local service: it keeps running.
    New-Item -ItemType Directory -Force $weavrHome | Out-Null
    $env:WEAVR_HOME = $weavrHome
    $daemon = Start-Process -FilePath $exePath -ArgumentList @("daemon", "run") -PassThru -WindowStyle Hidden
    Remove-Item Env:WEAVR_HOME
    # Until it has written where it is: a busy machine takes longer than any fixed pause.
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (Test-Path (Join-Path $weavrHome "daemon.json")) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }
    $out = Invoke-Installer $common
    $renamed = @(Get-ChildItem $installDir -Filter "weavr.old-*.exe").Count -ge 1 -and @(Get-ChildItem $installDir -Filter "weavr-core.old-*.exe").Count -ge 1
    Check "update while running" ((Test-Path $exePath) -and (Test-Path $corePath) -and $renamed -and -not $daemon.HasExited -and $out -match "weavr \d") $out
    # The two may come from different builds for a while: the new weavr uses the old service.
    $servicePid = (Get-Content -Raw (Join-Path $weavrHome "daemon.json") | ConvertFrom-Json).pid
    $listed = Invoke-Weavr @("session", "start", "--name", "deneme")
    $service = Get-Process -Id $servicePid -ErrorAction SilentlyContinue
    Check "the running service answers the new weavr" ($listed -match "deneme" -and $service.ProcessName -like "weavr-core*") "$listed $($service.ProcessName)"

    # A release from before the split has no service of its own; it goes in beside this one.
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "0.0.1" })
    Check "an earlier release with one program installs" ((Test-Path $exePath) -and (Test-Path $corePath) -and $out -match "weavr \d") $out

    $before = (Get-Sha256 $exePath) + (Get-Sha256 $corePath)
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.9" })
    Check "checksum mismatch installs nothing" ($out -match "checksum|toplam" -and ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before) $out

    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.8" })
    Check "a manifest pointing to plain HTTP is refused" ($out -match "HTTPS" -and ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before) $out

    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.7" })
    Check "a download that is forwarded is followed" ($out -match "installed weavr|weavr \S+ kuruldu" -and $out -notmatch "releases/files") $out
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.6" })
    Check "if nobody answers there, the copy beside the list is taken" ($out -match "installed weavr|weavr \S+ kuruldu" -and $out -match "$base/releases/files/weavr-9\.9\.6-") $out
    $before = (Get-Sha256 $exePath) + (Get-Sha256 $corePath)
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.5" })
    Check "and it is compared like any other" ($out -match "checksum|toplam" -and ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before) $out

    foreach ($none in "9.9.4", "9.9.3", "9.9.2") {
        $out = Invoke-Installer ($common + @{ WEAVR_VERSION = $none })
        Check "what GitHub does not name so is not installed ($none)" ($out -match "GitHub" -and $out -notmatch "installed weavr|kuruldu" -and ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before) $out
    }
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.1" })
    Check "where GitHub cannot be asked, that is said and it goes on" ($out -match "with GitHub|GitHub'dakiyle" -and $out -match "installed weavr|kuruldu") $out
    $out = Invoke-Installer $common
    Check "nothing is said of GitHub where it names the same file" ($out -notmatch "GitHub" -and $out -match "installed weavr|kuruldu") $out

    $out = Invoke-Installer @{ WEAVR_RELEASES_URL = "http://example.com/releases"; WEAVR_INSTALL_DIR = $installDir; WEAVR_NO_MODIFY_PATH = "1" }
    Check "plain HTTP releases are refused" ($out -match "HTTPS") $out

    # Turkish letters are written as escapes. One that was encoded twice begins with one of these three.
    $twice = [regex]::Matches((Get-Content -Raw (Join-Path $PSScriptRoot "install.ps1")), "\\u00c[345]\\u00")
    Check "the texts hold no broken letters" ($twice.Count -eq 0) "found $($twice.Count)"

    # An antivirus program looks at a program for a moment, and Windows renames nothing that is open.
    # Held from before the installer starts until a while after it has put the service in its place.
    $stamps = @(Get-ChildItem $installDir -Filter "weavr-core.old-*.exe").Name
    $look = [PowerShell]::Create().AddScript({
        param($program, $dir, $stamps)
        $file = [IO.File]::Open($program, "Open", "Read", "Read")
        try {
            $until = [DateTime]::UtcNow.AddSeconds(60)
            while ([DateTime]::UtcNow -lt $until -and -not (Get-ChildItem $dir -Filter "weavr-core.old-*.exe" | Where-Object { $stamps -notcontains $_.Name })) { Start-Sleep -Milliseconds 50 }
            Start-Sleep -Milliseconds 1500
        } finally { $file.Close() }
    }).AddArgument($exePath).AddArgument($installDir).AddArgument($stamps)
    $looking = $look.BeginInvoke()
    $out = Invoke-Installer $common
    $look.EndInvoke($looking) | Out-Null
    $look.Dispose()
    $left = @(Get-ChildItem $installDir -Filter "*.new-*").Count
    Check "a program that is looked at for a moment is waited for" ($left -eq 0 -and $out -match "installed weavr|kuruldu") "left=$left $out"
    $before = (Get-Sha256 $exePath) + (Get-Sha256 $corePath)

    # An update that cannot finish: weavr.exe is held open, so it cannot be put aside.
    Set-Content -Path (Join-Path $installDir "weavr-core.old-1.exe") -Value "an earlier copy"
    $held = [IO.File]::Open($exePath, "Open", "Read", "Read")
    try { $out = Invoke-Installer $common } finally { $held.Close() }
    $whole = ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before
    $left = @(Get-ChildItem $installDir -Filter "*.new-*").Count
    Check "a failed update leaves both programs and the earlier copies" ($whole -and $left -eq 0 -and (Test-Path (Join-Path $installDir "weavr-core.old-1.exe")) -and $out -notmatch "installed weavr|kuruldu") "left=$left $out"

    # A computer that lets no new program start, as a virus scanner or a rule of a company does:
    # what worked goes on, and the person reads who stopped it. The rule here is one of the folder.
    $rule = "*S-1-1-0:(OI)(IO)(X)"
    & icacls.exe $installDir /deny $rule /Q | Out-Null
    try {
        $out = Invoke-Installer $common
        $whole = ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before
        $left = @(Get-ChildItem $installDir -Filter "*.new-*").Count
        Check "a program Windows does not let start replaces nothing" ($whole -and $left -eq 0 -and $out -notmatch "installed weavr|kuruldu") "left=$left $out"
        Check "and it is said what stopped it and what helps" ($out -match "weavr-core\.exe" -and $out -match "antivirus|vir\S+s program" -and $out.Replace("`r`n", "").Contains($installDir) -and $out -notmatch "NativeCommandFailed|\{0\}|\\u0") $out
        # What Windows wrote down about it is named instead of a guess.
        $record = 'function Get-WinEvent($FilterHashtable, $ErrorAction) { if ($FilterHashtable.LogName -like ''*Defender*'') { $f = (Get-ChildItem ''DIR'' -Filter ''weavr-core.new-*.exe'').Name; [pscustomobject]@{ Id = 1121; Message = (''Path: C:\x\'' + $f) } } }'.Replace("DIR", $installDir)
        $out = Invoke-Installer $common $record
        Check "a rule of Defender is named" ($out -match "Microsoft Defender" -and $out -match "attack surface reduction|sald\S+r\S+ y\S+zeyi") $out
        $out = Invoke-Installer $common $record.Replace("1121", "1116")
        Check "a find of Defender is no invitation to allow it" ($out -match "Microsoft Defender" -and $out -match "do not allow it|izin verme") $out
    } finally {
        & icacls.exe $installDir /remove:d "*S-1-1-0" /Q | Out-Null
    }
    $fresh = Join-Path $root "fresh"
    New-Item -ItemType Directory $fresh | Out-Null
    & icacls.exe $fresh /deny $rule /Q | Out-Null
    $freshKey = "Software\WeavrInstallTest-" + [Guid]::NewGuid().ToString("N")
    [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($freshKey).Close()
    try {
        $out = Invoke-Installer @{ WEAVR_RELEASES_URL = "$base/releases"; WEAVR_INSTALL_DIR = $fresh; WEAVR_TEST_ENV_KEY = $freshKey }
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($freshKey); $path = $key.GetValue("Path"); $key.Close()
        Check "on a new computer neither a program nor a PATH is left" (-not (Get-ChildItem $fresh) -and -not $path) "path=$path $out"
    } finally {
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($freshKey, $false)
    }

    # Without the daily look: the command turns it off, before the service would look a first time.
    # A home of its own, so that no other Weavr of this computer is asked. Inside a terminal of
    # Weavr the service refuses this to everybody, and this check fails there. That it goes on at
    # all is part of it: the service that was started must not keep the output open.
    $quiet = Join-Path $root "quiet"
    $out = Invoke-Installer ($common + @{ WEAVR_NO_AUTO_UPDATE = "1"; WEAVR_HOME = $quiet })
    $state = Join-Path $quiet "update.json"
    $off = (Test-Path $state) -and (Get-Content -Raw $state | ConvertFrom-Json).off
    $env:WEAVR_HOME = $quiet
    & $exePath daemon stop --yes | Out-Null
    Remove-Item Env:WEAVR_HOME
    Check "it installs without the daily look" ($off -and $out -match "installed weavr|kuruldu" -and $out -notmatch "still on|h\S+l\S+ a\S+k") $out
    # A service that cannot start: the file stands where its folder would be.
    $blocked = Join-Path $root "blocked"
    Set-Content -Path $blocked -Value "a file"
    $out = Invoke-Installer ($common + @{ WEAVR_NO_AUTO_UPDATE = "1"; WEAVR_HOME = $blocked })
    Check "if that did not work, it is said, and Weavr is installed all the same" ($out -match "still on|h\S+l\S+ a\S+k" -and $out -match "done\.|tamam\." -and $out -match "weavr update --off") $out

    # The power went between the two renames of an earlier run: the next one, though it installs
    # nothing itself, gives the program its name back.
    Get-ChildItem $installDir -Filter "weavr-core.old-*.exe" | Remove-Item -Force -ErrorAction SilentlyContinue
    Rename-Item $corePath "weavr-core.old-2.exe"
    $out = Invoke-Installer ($common + @{ WEAVR_VERSION = "9.9.9" })
    Check "a program an earlier run left aside comes back" ((Test-Path $corePath) -and ((Get-Sha256 $exePath) + (Get-Sha256 $corePath)) -eq $before) $out

    # On a Turkish Windows, with a weavr of the person's own first on the PATH: the note names its
    # path as it is, and the installation goes on to its end.
    $own = Join-Path $root "users\own"
    New-Item -ItemType Directory -Force $own | Out-Null
    Copy-Item $exePath (Join-Path $own "weavr.exe")
    $out = Invoke-Installer $common "function Get-Culture { [cultureinfo]'tr-TR' }; `$env:Path = '$own;' + `$env:Path"
    Check "in Turkish, another weavr on the PATH is named and stops nothing" ($out.Replace("`r`n", "").Contains("$own\weavr.exe") -and $out -match "tamam\." -and $out -notmatch "Unescape") $out

    # PATH: a throwaway registry key stands in for HKCU\Environment. Variables in the PATH
    # stay unexpanded, its type stays, and the folder is added once.
    $keyName = "Software\WeavrInstallTest-" + [Guid]::NewGuid().ToString("N")
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($keyName)
    try {
        $key.SetValue("Path", "%USERPROFILE%\tools;C:\Other", [Microsoft.Win32.RegistryValueKind]::ExpandString)
        $pathVars = @{ WEAVR_RELEASES_URL = "$base/releases"; WEAVR_INSTALL_DIR = $installDir; WEAVR_TEST_ENV_KEY = $keyName }
        $out = Invoke-Installer $pathVars
        Check "it is said beforehand that the PATH changes" (($out -split "installed weavr|kuruldu")[0].Replace("`r`n", "") -match ([regex]::Escape($installDir) + ".*PATH")) $out
        $null = Invoke-Installer $pathVars
        $raw = [string]$key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = $key.GetValueKind("Path")
        $count = @($raw -split ";" | Where-Object { $_ -ieq $installDir }).Count
        Check "PATH keeps its variables and type, folder added once" ($raw.StartsWith("%USERPROFILE%\tools;C:\Other;") -and $kind -eq "ExpandString" -and $count -eq 1) "raw=$raw kind=$kind count=$count"
    } finally {
        $key.Close()
        [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($keyName, $false)
    }
} finally {
    if ($daemon -and -not $daemon.HasExited) {
        $env:WEAVR_HOME = $weavrHome
        & (Join-Path $installDir "weavr.exe") daemon stop --yes | Out-Null
        Remove-Item Env:WEAVR_HOME
        Start-Sleep -Seconds 1
        if (-not $daemon.HasExited) { Stop-Process -Id $daemon.Id -Force }
    }
    # `python` may only be a launcher: what it started has to end with it.
    if ($server -and -not $server.HasExited) { & taskkill.exe /PID $server.Id /T /F | Out-Null }
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
if ($failures -gt 0) { Write-Host "$failures failed"; exit 1 }
Write-Host "all passed"
