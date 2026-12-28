# Brings the newest copy of the Warden database to this computer.
#   .\Save-Warden.ps1 -Server user@host -Key C:\path\to\key            once
#   .\Save-Warden.ps1 -Server user@host -Key C:\path\to\key -Install   every day
# A missed day is caught up when the computer is on again.
param(
    [Parameter(Mandatory)][string]$Server,
    [Parameter(Mandatory)][string]$Key,
    [string]$Folder = (Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Warden\backups'),
    [int]$Keep = 60,
    [string]$At = '12:30',
    [switch]$Install
)
$ErrorActionPreference = 'Stop'

if ($Install) {
    $arguments = "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$PSCommandPath`"" +
        " -Server `"$Server`" -Key `"$Key`" -Folder `"$Folder`" -Keep $Keep"
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $arguments
    $trigger = New-ScheduledTaskTrigger -Daily -At $At
    $settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit (New-TimeSpan -Minutes 30) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 10)
    Register-ScheduledTask -TaskName 'Warden backup' -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
    Write-Output "Every day at $At, in $Folder"
}

New-Item -ItemType Directory -Force $Folder | Out-Null
$log = Join-Path $Folder 'backup.log'
function Note($text) {
    $line = '{0:yyyy-MM-dd HH:mm:ss} {1}' -f (Get-Date), $text
    Add-Content -Path $log -Value $line
    Write-Output $line
}

$part = $null
try {
    $ssh = "ssh -i `"$Key`" -o BatchMode=yes -o ConnectTimeout=20 $Server"
    # cmd keeps the bytes as they are; PowerShell 5 would change them.
    $answer = cmd /c "$ssh name"
    if ($LASTEXITCODE -ne 0) { throw 'the server did not answer' }
    if ("$answer" -notmatch '^([0-9a-f]{64})  (warden-\d{4}-\d\d-\d\d\.db)$') { throw 'unexpected answer' }
    $hash, $name = $Matches[1], $Matches[2]
    $file = Join-Path $Folder $name
    if (Test-Path $file) { Note "$name is already here"; exit 0 }

    $part = "$file.part"
    cmd /c "$ssh get $name > `"$part.gz`""
    if ($LASTEXITCODE -ne 0) { throw 'the copy was interrupted' }
    $from = [IO.File]::OpenRead("$part.gz")
    $to = [IO.File]::Create($part)
    try {
        $unpacked = New-Object IO.Compression.GZipStream($from, [IO.Compression.CompressionMode]::Decompress)
        $unpacked.CopyTo($to)
    } finally {
        $to.Dispose()
        $from.Dispose()
    }
    if ((Get-FileHash $part -Algorithm SHA256).Hash -ne $hash) { throw 'the copy is damaged' }
    Move-Item $part $file
    Note "$name saved"
    # Only the copies made here are removed, the oldest first.
    Get-ChildItem $Folder -Filter 'warden-????-??-??.db' | Sort-Object Name -Descending |
        Select-Object -Skip ([Math]::Max($Keep, 1)) | Remove-Item
} catch {
    Note "FAILED: $_"
    exit 1
} finally {
    if ($part) { Remove-Item "$part.gz", $part -ErrorAction SilentlyContinue }
}
