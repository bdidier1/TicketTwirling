@echo off
chcp 65001 >nul
cd /d "%~dp0"

:: ===========================================================================
::  Ouvre l'application Twirling POS (une vraie fenetre Windows).
::  Vous pouvez aussi double-cliquer directement sur TicketTwirling.exe :
::  ce lanceur ajoute seulement l'autorisation du pare-feu pour les telephones.
:: ===========================================================================
if not exist "%~dp0TicketTwirling.exe" (
    echo ERREUR : TicketTwirling.exe est introuvable dans ce dossier.
    echo Retelechargez l'application, ou reconstruisez-la avec Construire.bat.
    echo.
    pause
    exit /b 1
)

:: Pare-feu : autorise le port 8000 (une seule fois, demande admin)
netsh advfirewall firewall show rule name="Twirling POS" >nul 2>&1
if errorlevel 1 (
    echo Premiere configuration du pare-feu pour l'acces telephone...
    powershell -Command "Start-Process netsh -ArgumentList 'advfirewall firewall add rule name=\"Twirling POS\" dir=in action=allow protocol=TCP localport=8000 profile=any' -Verb RunAs -Wait"
)
:: Pare-feu : recherche de la caisse principale par les caisses secondaires (UDP 47800)
netsh advfirewall firewall show rule name="Twirling POS caisses" >nul 2>&1
if errorlevel 1 (
    powershell -Command "Start-Process netsh -ArgumentList 'advfirewall firewall add rule name=\"Twirling POS caisses\" dir=in action=allow protocol=UDP localport=47800 profile=any' -Verb RunAs -Wait"
)

start "" "%~dp0TicketTwirling.exe"
exit /b 0
