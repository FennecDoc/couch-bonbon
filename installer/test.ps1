# Install test for the Couch Bonbon installer (Phase 9). Windows CI runs it on a fresh runner:
#   pwsh installer/test.ps1 -Setup <setup.exe> -Version <x.y.z> -NewerSetup <setup.exe> -NewerVersion <x.y.z>
# It installs, updates, refuses a downgrade, refuses to uninstall while the launcher runs,
# uninstalls keeping your data, and uninstalls removing it, checking each step.
# It changes the current user's Start menu, registry and %APPDATA%: run it only on a throwaway machine.

param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $NewerSetup,
    [Parameter(Mandatory)] [string] $NewerVersion
)
$ErrorActionPreference = 'Stop'

$App = Join-Path $env:LOCALAPPDATA 'Programs\Couch Bonbon'
$Exe = Join-Path $App 'couch_launcher.exe'
$Roaming = Join-Path $env:APPDATA 'couch_bonbon'
$Local = Join-Path $env:LOCALAPPDATA 'couch_bonbon'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{E6A6429B-AE19-4E78-AF7F-0156BACE3C13}_is1'
$StartLink = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Couch Bonbon.lnk'
$Classes = 'HKCU:\Software\Classes'
$Logs = Join-Path $env:RUNNER_TEMP 'installer-logs'
New-Item -ItemType Directory -Force $Logs | Out-Null

# Every data folder the launcher uses (couch_contract/src/paths.rs), each gets a marker file.
$DataFolders = @(
    (Join-Path $Roaming 'config'),
    (Join-Path $Roaming 'saves\org.example.test'),
    (Join-Path $Roaming 'packages'),
    (Join-Path $Roaming 'logs'),
    (Join-Path $Local 'unpacked')
)

$script:Step = ''
function Step([string] $Name) { $script:Step = $Name; Write-Host "`n== $Name" }
function Check([bool] $Ok, [string] $What) {
    if ($Ok) { Write-Host "  [ OK ] $What" } else { Write-Host "  [FAIL] $What"; throw "$($script:Step): $What" }
}

function Run-Setup([string] $Path, [string] $Log) {
    $p = Start-Process -FilePath $Path -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CLOSEAPPLICATIONS', "/LOG=$(Join-Path $Logs $Log)")
    return $p.ExitCode
}

function Run-Uninstall([string[]] $Extra, [string] $Log) {
    $cmd = (Get-ItemProperty $UninstallKey).UninstallString.Trim('"')
    $argList = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$(Join-Path $Logs $Log)") + $Extra
    # The uninstaller re-starts itself from a temporary copy; -Wait waits for that too.
    Start-Process -FilePath $cmd -ArgumentList $argList -Wait | Out-Null
    Start-Sleep -Seconds 2
}

function Default-Value([string] $Key) {
    $item = Get-Item -LiteralPath $Key -ErrorAction SilentlyContinue
    if ($null -eq $item) { return $null }
    return $item.GetValue('')
}

Add-Type -Namespace Native -Name Shell -MemberDefinition @'
[DllImport("shell32.dll", CharSet = CharSet.Unicode)]
public static extern uint ExtractIconEx(string file, int index, System.IntPtr[] large, System.IntPtr[] small, uint count);
'@
function Icon-Count([string] $File) { [Native.Shell]::ExtractIconEx($File, -1, $null, $null, 0) }

function Link-Target([string] $Link) { (New-Object -ComObject WScript.Shell).CreateShortcut($Link).TargetPath }

function Write-Markers {
    foreach ($d in $DataFolders) {
        New-Item -ItemType Directory -Force $d | Out-Null
        Set-Content -LiteralPath (Join-Path $d 'marker.txt') -Value 'keep me'
    }
}
function Markers-Present { @($DataFolders | Where-Object { -not (Test-Path (Join-Path $_ 'marker.txt')) }).Count -eq 0 }

function Set-OpenCouchFiles([bool] $On) {
    $value = if ($On) { 'true' } else { 'false' }
    Set-Content -LiteralPath (Join-Path $Roaming 'config\launcher.toml') -Value "open_couch_files = $value"
}

$OurCommand = "`"$Exe`" --install `"%1`""

# ---------------------------------------------------------------------------------------
Step "1. Install $Version"
Check ((Icon-Count $Setup) -gt 0) 'the installer carries an icon'
Check ((Run-Setup $Setup 'install.log') -eq 0) 'silent install succeeded'
Check (Test-Path $Exe) "the launcher is in $App"
Check (Test-Path (Join-Path $App 'games\bonbon_rover')) 'the bundled games are installed'
Check (Test-Path (Join-Path $App 'licences\LICENSE-MIT.txt')) 'the licences are installed'
Check ((Icon-Count $Exe) -gt 0) 'the launcher exe carries an icon'
$u = Get-ItemProperty $UninstallKey
Check ($u.DisplayName -eq 'Couch Bonbon') "installed-apps entry named Couch Bonbon (got '$($u.DisplayName)')"
Check ($u.DisplayVersion -eq $Version) "installed-apps entry shows version $Version (got '$($u.DisplayVersion)')"
Check ($u.DisplayIcon -like '*couch_launcher.exe*') "installed-apps entry uses the launcher's icon (got '$($u.DisplayIcon)')"
Check ($u.Publisher -eq 'Couch Bonbon') "publisher Couch Bonbon (got '$($u.Publisher)')"
$uninstaller = $u.UninstallString.Trim('"')
Check (($uninstaller -like "$App\unins*.exe") -and (Test-Path $uninstaller)) "the uninstall command is the installed uninstaller (got '$($u.UninstallString)')"
Check (Test-Path $StartLink) 'Start menu shortcut'
Check ((Link-Target $StartLink) -eq $Exe) 'the shortcut starts the installed launcher'
Check (-not (Test-Path (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Couch Bonbon.lnk'))) 'no desktop shortcut by default'
Check ((Default-Value "$Classes\.couch") -eq 'CouchBonbon.Game') '.couch files open with Couch Bonbon'
Check ((Default-Value "$Classes\CouchBonbon.Game\shell\open\command") -eq $OurCommand) 'the open command is the installed launcher'
Check ((Default-Value "$Classes\CouchBonbon.Game\DefaultIcon") -eq "`"$Exe`",0") '.couch files use the launcher icon'

# ---------------------------------------------------------------------------------------
Step '2. The installed launcher finds and starts its games'
cargo xtask check-bundle $App
Check ($LASTEXITCODE -eq 0) 'check-bundle on the installed folder (self-check and real launches)'

# ---------------------------------------------------------------------------------------
Step "3. Data in every folder; double-click turned off in Settings"
Write-Markers
Set-OpenCouchFiles $false
New-Item -ItemType Directory -Force (Join-Path $App 'games\old_game') | Out-Null
Set-Content -LiteralPath (Join-Path $App 'games\old_game\left.txt') -Value 'a game dropped from the new version'
Check (Markers-Present) 'markers written'

# ---------------------------------------------------------------------------------------
Step "4. Update to $NewerVersion"
# The windowed launcher runs on the CI runner (found in the Phase 9 spike), so the update must close it.
$running = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 15
Check (-not $running.HasExited) "the launcher is running (pid $($running.Id))"
Check ((Run-Setup $NewerSetup 'update.log') -eq 0) 'silent update succeeded'
Start-Sleep -Seconds 2
$closed = $running.HasExited
if (-not $closed) { Stop-Process -Id $running.Id -Force }
Check $closed 'the update closed the running launcher'
Check ((Get-ItemProperty $UninstallKey).DisplayVersion -eq $NewerVersion) "installed-apps entry shows $NewerVersion"
Check (Markers-Present) 'every data folder kept'
Check (-not (Test-Path (Join-Path $App 'games\old_game'))) 'a bundled game dropped from the new version is gone'
Check (Test-Path (Join-Path $App 'games\bonbon_rover')) 'the bundled games are there'
Check ($null -eq (Default-Value "$Classes\CouchBonbon.Game\shell\open\command")) 'double-click stays off (the Settings switch is respected)'
Set-OpenCouchFiles $true

# ---------------------------------------------------------------------------------------
Step "5. The older installer ($Version) refuses to downgrade; the same version reinstalls"
Check ((Run-Setup $Setup 'downgrade.log') -ne 0) 'it exits with an error'
Check ((Get-ItemProperty $UninstallKey).DisplayVersion -eq $NewerVersion) "still $NewerVersion"
# Every CI build has the same version, so this repair is what an update on the laptop does.
Remove-Item -LiteralPath (Join-Path $App 'games\comfort_lab') -Recurse -Force
Check ((Run-Setup $NewerSetup 'repair.log') -eq 0) "the $NewerVersion installer runs again over $NewerVersion (a repair)"
Check ((Get-ItemProperty $UninstallKey).DisplayVersion -eq $NewerVersion) "still $NewerVersion"
Check (Test-Path (Join-Path $App 'games\comfort_lab\manifest.toml')) 'a deleted bundled game is put back'
Check (Markers-Present) 'every data folder kept'

# Back on, as at a normal start, for the next steps.
Check ((Start-Process -FilePath $Exe -ArgumentList '--register-filetype' -Wait -PassThru).ExitCode -eq 0) '--register-filetype'
Check ((Default-Value "$Classes\CouchBonbon.Game\shell\open\command") -eq $OurCommand) 'double-click is on again'

# ---------------------------------------------------------------------------------------
Step '6. Uninstall refuses while the launcher runs'
$running = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 15
Check (-not $running.HasExited) "the launcher is running (pid $($running.Id))"
try { Run-Uninstall @() 'uninstall-running.log' } finally {
    $stillRunning = -not $running.HasExited
    if ($stillRunning) { Stop-Process -Id $running.Id -Force; $running.WaitForExit() }
}
Check $stillRunning 'the uninstaller left the launcher running'
Check (Test-Path $Exe) 'nothing was removed'
Check (Test-Path $UninstallKey) 'still installed'

# ---------------------------------------------------------------------------------------
Step '7. Uninstall keeps your data and a portable copy registration'
$portable = 'E:\couch_bonbon\couch_launcher.exe'
Set-Item -LiteralPath "$Classes\CouchBonbon.Game\shell\open\command" -Value "`"$portable`" --install `"%1`""
Run-Uninstall @() 'uninstall.log'
Check (-not (Test-Path $Exe)) 'the program is gone'
Check (-not (Test-Path $App)) 'the program folder is gone'
Check (-not (Test-Path $UninstallKey)) 'the installed-apps entry is gone'
Check (-not (Test-Path $StartLink)) 'the Start menu shortcut is gone'
Check (Markers-Present) 'every data folder kept'
Check ((Default-Value "$Classes\CouchBonbon.Game\shell\open\command") -like "*$portable*") "the portable copy's registration is left alone"
Remove-Item -LiteralPath "$Classes\CouchBonbon.Game" -Recurse -Force
Remove-Item -LiteralPath "$Classes\.couch" -Recurse -Force

# ---------------------------------------------------------------------------------------
Step '8. Uninstall with /REMOVEDATA removes your data, and only that'
Check ((Run-Setup $NewerSetup 'install-again.log') -eq 0) 'installed again'
Check ((Default-Value "$Classes\CouchBonbon.Game\shell\open\command") -eq $OurCommand) 'registered again'
$neighbour = Join-Path $env:APPDATA 'couch_bonbon_neighbour'
New-Item -ItemType Directory -Force $neighbour | Out-Null
Run-Uninstall @('/REMOVEDATA') 'uninstall-removedata.log'
Check (-not (Test-Path $App)) 'the program folder is gone'
Check (-not (Test-Path $Roaming)) "$Roaming is gone"
Check (-not (Test-Path $Local)) "$Local is gone"
Check (Test-Path $neighbour) 'a folder next to it is untouched'
Check ($null -eq (Default-Value "$Classes\CouchBonbon.Game\shell\open\command")) 'its own .couch registration is removed'
Remove-Item -LiteralPath $neighbour -Recurse -Force

Write-Host "`ninstaller test passed"
