@echo off
chcp 65001 >nul
title Autoriser l'acces telephone (pare-feu)

:: --- Demande les droits administrateur (obligatoire pour le pare-feu) ---
net session >nul 2>&1
if %errorlevel% neq 0 (
    echo Autorisation administrateur necessaire...
    powershell -Command "Start-Process '%~f0' -Verb RunAs"
    exit /b
)

echo ============================================
echo   Autorisation du reseau local (telephone)
echo ============================================
echo.

:: On (re)cree une regle pare-feu autorisant les ports de l'application.
:: profile=any => fonctionne meme si le Wi-Fi est classe "Public" par Windows.
netsh advfirewall firewall delete rule name="Twirling POS" >nul 2>&1
netsh advfirewall firewall add rule name="Twirling POS" dir=in action=allow protocol=TCP localport=5173,8000 profile=any

echo.
echo  C'est fait. Les telephones du meme Wi-Fi peuvent maintenant
echo  se connecter a l'application.
echo.
echo  A ne faire qu'UNE SEULE FOIS. Ensuite, lancez l'app
echo  normalement avec Lancer-POS.bat.
echo.
pause
