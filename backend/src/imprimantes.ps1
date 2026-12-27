# Lancé une fois en administrateur par l'installateur (TicketTwirling.exe --installer-imprimantes).
# Prépare Windows pour les imprimantes à tickets EPSON, en USB comme en Ethernet direct.
param([string]$Programme, [string]$Version, [switch]$Retirer)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$dossier = $PSScriptRoot
$exe = Join-Path $dossier 'ImprimantesTicketTwirling.exe'
$tache = 'TicketTwirling - Imprimantes'
$regle = 'TicketTwirlingImprimantes'
$journal = Join-Path $dossier 'installation.txt'
try {
    if (Get-ScheduledTask -TaskName $tache -ErrorAction SilentlyContinue) {
        Stop-ScheduledTask -TaskName $tache -ErrorAction SilentlyContinue
        Unregister-ScheduledTask -TaskName $tache -Confirm:$false
    }
    # L'ancien programme se ferme : attendre qu'il libère son fichier.
    for ($i = 0; $i -lt 20 -and (Get-Process ImprimantesTicketTwirling -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    Remove-NetFirewallRule -Name $regle -ErrorAction SilentlyContinue
    if ($Retirer) {
        Get-NetIPAddress -IPAddress 192.168.192.10, 169.254.192.10 -ErrorAction SilentlyContinue | Remove-NetIPAddress -Confirm:$false -ErrorAction SilentlyContinue
        Remove-Item $exe, (Join-Path $dossier 'version.txt'), (Join-Path $dossier 'adresses.txt'), (Join-Path $dossier 'journal.txt'), $journal -Force -ErrorAction SilentlyContinue
        exit 0
    }
    Copy-Item -LiteralPath $Programme -Destination $exe -Force
    # Pilote fourni avec Windows : TicketTwirling envoie des tickets déjà prêts (ESC/POS).
    if (-not (Get-PrinterDriver -Name 'Generic / Text Only' -ErrorAction SilentlyContinue)) {
        Add-PrinterDriver -Name 'Generic / Text Only'
    }
    # Demandes d'adresse des imprimantes Ethernet branchées en direct.
    New-NetFirewallRule -Name $regle -DisplayName $tache -Direction Inbound -Protocol UDP -LocalPort 67 -Program $exe -Profile Any -Action Allow | Out-Null
    $action = New-ScheduledTaskAction -Execute $exe -Argument '--service-imprimantes'
    $compte = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -LogonType ServiceAccount -RunLevel Highest
    # Priorité 4 = normale. Par défaut (7), Windows fait passer le disque après tout le reste :
    # au démarrage d'un PC lent, le programme mettait plusieurs minutes à répondre.
    $options = New-ScheduledTaskSettingsSet -Priority 4 -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 100 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName $tache -Action $action -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $compte -Settings $options -Force | Out-Null
    Start-ScheduledTask -TaskName $tache
    Set-Content -LiteralPath (Join-Path $dossier 'version.txt') -Value $Version -Encoding ASCII
    Set-Content -LiteralPath $journal -Value "Imprimantes configurees le $(Get-Date)" -Encoding UTF8
    exit 0
} catch {
    Set-Content -LiteralPath $journal -Value "ERREUR : $($_.Exception.Message)" -Encoding UTF8
    exit 1
}
