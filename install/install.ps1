# Installs the weavr command on Windows:
#
#   powershell -c "irm https://weavr.dev/install.ps1 | iex"
#
# weavr.exe and weavr-core.exe, the local service that keeps your sessions, go
# into %LOCALAPPDATA%\Programs\weavr, added to your PATH. No administrator rights, no change
# to the execution policy. The download is checked against the SHA-256 in the release
# manifest, and that against the one GitHub names for the same version, before anything
# changes. Running it again updates weavr; a running local service
# (your sessions) keeps going on the old version until it restarts.
#
# "irm | iex" passes no arguments, so options come from the environment:
#   WEAVR_VERSION         a release (default: latest)
#   WEAVR_INSTALL_DIR     where the two programs go
#   WEAVR_NO_MODIFY_PATH  1 leaves the user's PATH alone
#   WEAVR_NO_AUTO_UPDATE  1 turns off the daily look for a new version (weavr update --off)
#   WEAVR_RELEASES_URL    where releases come from (tests)
#   WEAVR_TEST_ENV_KEY    a registry key under HKCU used instead of Environment (tests)
#
# This file is ASCII on purpose: without a charset from the server, Windows PowerShell would
# misread other bytes. Turkish messages are written with \u escapes and decoded when shown.

# Its own scope: under "irm | iex" it would otherwise set the caller's variables.
& {
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$turkish = (Get-Culture).Name -like "tr*"
# $what takes the place of {0} and {1}: a path must not go through Unescape.
function Text($en, $tr, $what) { $(if ($turkish) { [regex]::Unescape($tr) } else { $en }) -f $what }
function Say($en, $tr, $what) { Write-Host ("weavr: " + (Text $en $tr $what)) }
# throw, not exit: under "irm | iex", exit would close the person's window.
function Fail($en, $tr, $what) { throw ("weavr: " + (Text $en $tr $what)) }

$releases = if ($env:WEAVR_RELEASES_URL) { $env:WEAVR_RELEASES_URL.TrimEnd("/") } else { "https://weavr.dev/releases" }
if (-not ($releases -match "^https://" -or $releases -match "^http://(127\.0\.0\.1|localhost)(:\d+)?(/|$)")) {
    Fail "downloads must use HTTPS: {0}" "indirme HTTPS ile yap\u0131lmal\u0131: {0}" $releases
}
$version = if ($env:WEAVR_VERSION) { $env:WEAVR_VERSION } else { "latest" }
if ($version -notmatch "^(latest|\d+\.\d+\.\d+([.+-][0-9A-Za-z.-]+)?)$") {
    Fail "unknown version: {0}" "bilinmeyen s\u00fcr\u00fcm: {0}" $version
}
$arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
# Windows on ARM runs the x64 build.
if ($arch -ne "AMD64" -and $arch -ne "ARM64") {
    Fail "no build for {0} Windows yet" "{0} Windows i\u00e7in hen\u00fcz derleme yok" $arch
}
$target = "windows-x86_64"
$dir = if ($env:WEAVR_INSTALL_DIR) { $env:WEAVR_INSTALL_DIR.TrimEnd("\") } else { Join-Path $env:LOCALAPPDATA "Programs\weavr" }
$exe = Join-Path $dir "weavr.exe"

# Windows renames nothing that another program has open, and an antivirus program looks at a new
# program for a moment. So this goes on trying for five seconds.
function Move-Program($from, $name) {
    for ($try = 1; ; $try++) {
        try { Rename-Item -LiteralPath $from -NewName $name; return }
        catch { if ($try -eq 20) { throw } }
        Start-Sleep -Milliseconds 250
    }
}

function Get-Url($url, $file) {
    # Windows' own curl.exe when there is one (Windows 10 1803 or newer); PowerShell otherwise.
    $curl = Join-Path $env:SystemRoot "System32\curl.exe"
    if (Test-Path $curl) {
        & $curl -fsSL --connect-timeout 20 $url -o $file
        if ($LASTEXITCODE) { Fail "cannot download {0}" "{0} indirilemedi" $url }
    } else {
        try { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file }
        catch { Fail "cannot download {0}" "{0} indirilemedi" $url }
    }
}

# What an address answers goes into a file; the number of the answer is returned, 0 for none.
function Get-Answer($url, $file) {
    $curl = Join-Path $env:SystemRoot "System32\curl.exe"
    if (Test-Path $curl) { return [int](& $curl -sL --connect-timeout 20 --max-time 40 -w "%{http_code}" $url -o $file) }
    try { Invoke-WebRequest -UseBasicParsing -TimeoutSec 40 -Uri $url -OutFile $file; return 200 }
    catch { if ($_.Exception.Response) { return [int]$_.Exception.Response.StatusCode } else { return 0 } }
}

# Starts a new program once, before it takes the place of one that works. If Windows or a virus
# scanner does not let it start, who did is looked up in what Windows wrote down, so that the
# person knows where to go. Weavr itself makes no exception anywhere.
function Test-Program($file, $keptEn, $keptTr) {
    $ask = New-Object Diagnostics.ProcessStartInfo $file, "--version"
    $ask.UseShellExecute = $false; $ask.RedirectStandardOutput = $true; $ask.CreateNoWindow = $true
    $since = (Get-Date).AddSeconds(-1); $ran = $null; $why = "?"
    # A scanner that has only just seen the file may hold it for a moment.
    foreach ($try in 1..3) {
        try { $ran = [Diagnostics.Process]::Start($ask); break }
        catch { $why = $_.Exception.GetBaseException().Message; if ($try -lt 3) { Start-Sleep -Seconds 1 } }
    }
    if ($ran) {
        $said = $ran.StandardOutput.ReadToEndAsync()
        if (-not $ran.WaitForExit(60000)) { $ran.Kill(); $why = "60 s" }
        # Negative: Windows ended it (0xC0000005 and the like).
        elseif ($ran.ExitCode -lt 0) { $why = "0x{0:X8}" -f $ran.ExitCode }
        else { return ($said.Result.Trim() -split "\s*\n") -join " " }
    }
    $leaf = Split-Path -Leaf $file
    $found = foreach ($log in @{ "Microsoft-Windows-Windows Defender/Operational" = 1116, 1117, 1121; "Microsoft-Windows-CodeIntegrity/Operational" = 3077; "Microsoft-Windows-AppLocker/EXE and DLL" = 8004 }.GetEnumerator()) {
        try { Get-WinEvent -FilterHashtable @{ LogName = $log.Key; Id = $log.Value; StartTime = $since } -ErrorAction Stop | Where-Object { "$($_.Message)".Contains($leaf) } } catch { }
    }
    $ids = @($found | ForEach-Object { $_.Id })
    $name = ($leaf -replace "\.new-\d+", "")
    $head = Text "Windows did not let {0} start: {1}" "Windows, {0} program\u0131n\u0131 ba\u015flatmad\u0131: {1}" @($name, $why)
    $what = if ($ids -contains 1116 -or $ids -contains 1117) {
        Text "Microsoft Defender takes it for malware; Windows Security > Protection history says for which. That can be a mistake, but do not allow it before you have asked us." "Microsoft Defender onu zararl\u0131 yaz\u0131l\u0131m san\u0131yor; hangisi oldu\u011fu Windows G\u00fcvenli\u011fi > Koruma ge\u00e7mi\u015fi sayfas\u0131nda yazar. Bu bir yanl\u0131\u015fl\u0131k olabilir ama bize sormadan izin verme."
    } elseif ($ids -contains 1121) {
        Text "Microsoft Defender stopped it by a rule against programs that few computers have (attack surface reduction). Weavr is new and not signed yet. Whoever looks after this computer can make an exception for {0}; then run this again." "Microsoft Defender onu, az bilgisayarda bulunan programlara kar\u015f\u0131 bir kuralla durdurdu (sald\u0131r\u0131 y\u00fczeyi azaltma). Weavr yeni ve hen\u00fcz imzal\u0131 de\u011fil. Bu bilgisayar\u0131n y\u00f6neticisi {0} i\u00e7in istisna tan\u0131mlayabilir; sonra bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    } elseif ($ids) {
        Text "A rule of this computer lets only known or signed programs start (Smart App Control, or one of your company). Weavr is not signed yet. Whoever looks after this computer can allow {0}; then run this again." "Bu bilgisayar\u0131n bir kural\u0131 yaln\u0131zca bilinen ya da imzal\u0131 programlar\u0131 ba\u015flat\u0131yor (Ak\u0131ll\u0131 Uygulama Denetimi ya da \u015firketinin kural\u0131). Weavr hen\u00fcz imzal\u0131 de\u011fil. Bu bilgisayar\u0131n y\u00f6neticisi {0} klas\u00f6r\u00fcne izin verebilir; sonra bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    } else {
        Text "Most likely an antivirus program or a rule of your company stopped it: Weavr is new and not signed yet. The history of that program names the file. Make an exception for {0} there, without turning the protection off, and run this again." "B\u00fcy\u00fck olas\u0131l\u0131kla bir vir\u00fcs program\u0131 ya da \u015firketinin bir kural\u0131 durdurdu: Weavr yeni ve hen\u00fcz imzal\u0131 de\u011fil. O program\u0131n ge\u00e7mi\u015finde dosyan\u0131n ad\u0131 yazar. Korumay\u0131 kapatmadan orada {0} i\u00e7in istisna tan\u0131mla ve bunu yeniden \u00e7al\u0131\u015ft\u0131r." $dir
    }
    throw "weavr: $head`n$(Text $keptEn $keptTr)`n$what"
}

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("weavr-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force $tmp | Out-Null
$installed = ""
try {
    Get-Url "$releases/$version.json" "$tmp\manifest.json"
    $m = Get-Content -Raw "$tmp\manifest.json" | ConvertFrom-Json
    $t = $m.targets.$target
    if (-not $t -or -not $t.url -or -not $t.sha256) {
        Fail "no build for {0} in release {1}" "{1} s\u00fcr\u00fcm\u00fcnde {0} i\u00e7in derleme yok" @($target, $version)
    }
    if (-not ($t.url -match "^https://" -or $t.url.StartsWith("$releases/", [StringComparison]::Ordinal))) {
        Fail "the manifest points outside HTTPS: {0}" "manifest HTTPS d\u0131\u015f\u0131n\u0131 g\u00f6steriyor: {0}" $t.url
    }

    Say "installing weavr {0} ({1})..." "weavr {0} kuruluyor ({1})..." @($m.version, $target)
    # Before anything changes, so that whoever does not want it can stop here.
    if ($env:WEAVR_NO_MODIFY_PATH -eq "1") {
        Say "the programs go into {0}." "programlar {0} klas\u00f6r\u00fcne konur." $dir
    } else {
        Say "the programs go into {0}, and that folder onto your PATH if it is not there." "programlar {0} klas\u00f6r\u00fcne konur; bu klas\u00f6r PATH'inde yoksa eklenir." $dir
    }
    if ($env:WEAVR_NO_AUTO_UPDATE -ne "1") {
        Say "unless you turn it off, Weavr looks on weavr.dev once a day for a new version and installs it. To turn it off: weavr update --off" "sen kapatmad\u0131k\u00e7a Weavr g\u00fcnde bir kez weavr.dev'de yeni s\u00fcr\u00fcme bakar ve onu kurar. Kapatmak i\u00e7in: weavr update --off"
    }
    # Whoever changed what weavr.dev offers would have to change the release at GitHub as well.
    # The address is made here and not read from the list. Weavr's own updates ask the same.
    $its = if ($t.version) { $t.version } else { $m.version }
    if ($its -notmatch "^[0-9A-Za-z.+-]+$") { Fail "unknown version: {0}" "bilinmeyen s\u00fcr\u00fcm: {0}" $its }
    $github = if ($releases -match "^http://") { "$releases/github" } else { "https://github.com" }
    $code = Get-Answer "$github/weavr-dev/weavr/releases/download/v$its/SHA256SUMS" "$tmp\sums"
    $sums = if ($code -eq 200) { [IO.File]::ReadAllText("$tmp\sums") } else { "" }
    $line = $sums -split "`n" | Where-Object { ($_.Trim() -split "\s+")[1] -ceq "weavr-$its-$target.zip" } | Select-Object -First 1
    $named = if ($line) { ($line.Trim() -split "\s+")[0] } else { "" }
    # A network that blocks GitHub gives no answer, or a page of its own. Nobody at weavr.dev can
    # bring that about, so it is said, and the installation goes on.
    if ($code -eq 404 -or ($code -eq 200 -and -not $named -and -not $sums.Contains("<"))) {
        Fail "GitHub has no weavr {0} for {1}, so it cannot be told whether this one is ours; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr/issues" "GitHub'da {1} i\u00e7in weavr {0} yok, bu y\u00fczden dosyan\u0131n bizim olup olmad\u0131\u011f\u0131 anla\u015f\u0131lam\u0131yor; hi\u00e7bir \u015fey kurulmad\u0131. L\u00fctfen bize bildir: https://github.com/weavr-dev/weavr/issues" @($its, $target)
    } elseif ($named -and $named -ne $t.sha256) {
        Fail "GitHub names another file for weavr {0} than weavr.dev does; nothing was installed. Please tell us: https://github.com/weavr-dev/weavr/issues" "GitHub, weavr {0} i\u00e7in weavr.dev'dekinden ba\u015fka bir dosya g\u00f6steriyor; hi\u00e7bir \u015fey kurulmad\u0131. L\u00fctfen bize bildir: https://github.com/weavr-dev/weavr/issues" $its
    } elseif (-not $named) {
        Say "GitHub does not answer here, so this file could not be compared with GitHub; it is compared with the list of weavr.dev alone" "GitHub buradan yan\u0131t vermiyor, bu y\u00fczden dosya GitHub'dakiyle kar\u015f\u0131la\u015ft\u0131r\u0131lamad\u0131; yaln\u0131zca weavr.dev'in listesiyle kar\u015f\u0131la\u015ft\u0131r\u0131l\u0131yor"
    }
    # The file may be at GitHub, which some networks block. A copy is beside the list, and is
    # compared like the file itself.
    $copy = "$releases/files/" + $t.url.Substring($t.url.LastIndexOf("/") + 1)
    try { Get-Url $t.url "$tmp\weavr.zip" }
    catch {
        if ($t.url -eq $copy) { throw }
        Say "cannot download {0}; taking the copy at {1}" "{0} indirilemedi; {1} adresindeki kopyas\u0131 al\u0131n\u0131yor" @($t.url, $copy)
        Get-Url $copy "$tmp\weavr.zip"
    }
    # .NET, not Get-FileHash or Expand-Archive: those fail when PowerShell 7 starts 5.1.
    $stream = [IO.File]::OpenRead("$tmp\weavr.zip")
    try { $got = -join ([Security.Cryptography.SHA256]::Create().ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) } finally { $stream.Close() }
    if ($got -ne $t.sha256.ToLowerInvariant()) {
        Fail "the download is damaged or was changed (checksum mismatch); nothing was installed" "indirilen dosya bozuk ya da de\u011fi\u015ftirilmi\u015f (sa\u011flama toplam\u0131 tutmuyor); hi\u00e7bir \u015fey kurulmad\u0131"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory("$tmp\weavr.zip", "$tmp\unpacked")
    if (-not (Test-Path "$tmp\unpacked\weavr.exe")) {
        Fail "the download holds no weavr.exe" "indirilen dosyada weavr.exe yok"
    }

    # A running weavr (the local service keeps your sessions) cannot be replaced but can be
    # renamed: the update never stops sessions. Both new files are copied in under names of
    # their own first, so that only renames are left. The service goes first: if this stops
    # halfway, a weavr is still there and finds a service it can start. Releases from before
    # the two were split have only weavr.exe.
    New-Item -ItemType Directory -Force $dir | Out-Null
    $stamp = [DateTime]::UtcNow.ToString("yyyyMMddHHmmssfff")
    $names = @("weavr-core", "weavr" | Where-Object { Test-Path "$tmp\unpacked\$_.exe" })
    foreach ($name in $names) {
        Copy-Item -LiteralPath "$tmp\unpacked\$name.exe" -Destination (Join-Path $dir "$name.new-$stamp.exe")
    }
    # Where they will stay, and not in the temporary folder: rules often name folders.
    foreach ($name in $names) {
        $installed = Test-Program (Join-Path $dir "$name.new-$stamp.exe") "Nothing was changed." "Hi\u00e7bir \u015fey de\u011fi\u015ftirilmedi."
    }
    foreach ($name in $names) {
        $place = Join-Path $dir "$name.exe"
        if (Test-Path -LiteralPath $place) { Move-Program $place "$name.old-$stamp.exe" }
        Move-Program (Join-Path $dir "$name.new-$stamp.exe") "$name.exe"
    }
    # Both are in place. Earlier copies that something still runs stay until a later update.
    Get-ChildItem -LiteralPath $dir -Filter "weavr*.old-*.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
} finally {
    # Also after Ctrl+C, and for an earlier run that the power ended between two renames: a
    # program that is missing gets its latest copy back.
    foreach ($name in "weavr-core", "weavr") {
        if (Test-Path -LiteralPath (Join-Path $dir "$name.exe")) { continue }
        Get-ChildItem -LiteralPath $dir -Filter "$name.old-*.exe" -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Last 1 |
            ForEach-Object { Rename-Item -LiteralPath $_.FullName -NewName "$name.exe" -ErrorAction SilentlyContinue }
    }
    Get-ChildItem -LiteralPath $dir -Filter "weavr*.new-*.exe" -ErrorAction SilentlyContinue |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}

if ($env:WEAVR_NO_MODIFY_PATH -ne "1") {
    # The raw user PATH, so %VARIABLES% in it stay unexpanded and keep their type.
    $testKey = $env:WEAVR_TEST_ENV_KEY
    $keyName = if ($testKey) { $testKey } else { "Environment" }
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($keyName, $true)
    try {
        $raw = [string]$key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $listed = $raw -split ";" | Where-Object { $_.Trim().TrimEnd("\") -ieq $dir }
        if (-not $listed) {
            $kind = if ($key.GetValueNames() -contains "Path") { $key.GetValueKind("Path") } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
            $key.SetValue("Path", $(if ($raw) { "$($raw.TrimEnd(';'));$dir" } else { $dir }), $kind)
            # Setting any user variable tells running programs the environment changed.
            if (-not $testKey) {
                [Environment]::SetEnvironmentVariable("WEAVR_INSTALLING", "1", "User")
                [Environment]::SetEnvironmentVariable("WEAVR_INSTALLING", $null, "User")
            }
        }
    } finally {
        $key.Close()
    }
    if (($env:Path -split ";") -notcontains $dir) { $env:Path += ";$dir" }
}

Say "installed {0}" "{0} kuruldu" $installed
# Another weavr earlier on PATH (one built with cargo, say) is left alone (CLI rule 1).
$first = Get-Command weavr -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($first -and $first.Source -ne $exe) {
    Say "note: another weavr comes first on your PATH and was not changed: {0}" "not: PATH'te \u00f6nce ba\u015fka bir weavr var ve de\u011fi\u015ftirilmedi: {0}" $first.Source
}
if (Get-ChildItem -Path $dir -Filter "weavr*.old-*.exe" -ErrorAction SilentlyContinue) {
    Say "your running sessions keep the previous version until the local service restarts." "\u00e7al\u0131\u015fan oturumlar\u0131n yerel servis yeniden ba\u015flayana kadar \u00f6nceki s\u00fcr\u00fcmle s\u00fcr\u00fcyor."
}
if ($env:WEAVR_NO_AUTO_UPDATE -eq "1") {
    # The command asks the service, which alone may change this. Started through the shell of
    # Windows, which hands on no handles: the service stays, and would keep the output of this
    # script open for whoever reads it.
    $off = $false
    try {
        $ask = Start-Process $exe "update --off" -WindowStyle Hidden -PassThru
        # Without this, Windows PowerShell forgets how it ended.
        $null = $ask.Handle
        $ask.WaitForExit()
        $off = $ask.ExitCode -eq 0
    } catch { }
    if ($off) {
        Say "it does not look for new versions by itself. To get one: weavr update" "yeni s\u00fcr\u00fcmlere kendili\u011finden bakmaz. Yeni s\u00fcr\u00fcm i\u00e7in: weavr update"
    } else {
        Say "looking for new versions is still on. To turn it off, in a terminal outside Weavr: weavr update --off" "yeni s\u00fcr\u00fcmlere bakma h\u00e2l\u00e2 a\u00e7\u0131k. Kapatmak i\u00e7in Weavr'\u0131n d\u0131\u015f\u0131ndaki bir terminalde: weavr update --off"
    }
}
Say "done. Open a new terminal and run: weavr" "tamam. Yeni bir terminal a\u00e7 ve \u00e7al\u0131\u015ft\u0131r: weavr"
}
