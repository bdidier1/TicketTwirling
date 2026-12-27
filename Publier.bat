@echo off
chcp 65001 >nul
title Publier une nouvelle version de TicketTwirling
cd /d "%~dp0"

:: ===========================================================================
::  Publie TicketTwirling.exe et Installer-TicketTwirling.exe sur GitHub
::  (section « Releases »).
::  Ensuite, sur chaque PC, le bouton « Mettre a jour » de l'application
::  l'installe en gardant les donnees du PC.
::
::  Avant : augmentez le numero de version dans backend\Cargo.toml
::  (ligne version = "1.0.0" -> "1.0.1", "1.1.0"...). Sans cela, les PC
::  ne verront pas de nouvelle version.
::  Outils necessaires : Node.js, Rust et GitHub CLI (gh, connecte au compte).
:: ===========================================================================

set "REPO=bdidier1/TicketTwirling"

where gh >nul 2>&1
if errorlevel 1 (
    echo ERREUR : GitHub CLI est necessaire : https://cli.github.com/
    goto :fatal
)
gh auth status >nul 2>&1
if errorlevel 1 (
    echo ERREUR : connectez-vous d'abord a GitHub avec : gh auth login
    goto :fatal
)

:: Numero de version lu dans backend\Cargo.toml
set "VERSION="
for /f "tokens=2 delims==" %%v in ('findstr /b /c:"version = " "%~dp0backend\Cargo.toml"') do if not defined VERSION set "VERSION=%%~v"
set "VERSION=%VERSION: =%"
set "VERSION=%VERSION:"=%"
if "%VERSION%"=="" (
    echo ERREUR : numero de version introuvable dans backend\Cargo.toml
    goto :fatal
)

gh release view "v%VERSION%" --repo %REPO% >nul 2>&1
if not errorlevel 1 (
    echo ERREUR : la version %VERSION% est deja publiee.
    echo Augmentez le numero de version dans backend\Cargo.toml, puis relancez.
    goto :fatal
)

echo Version a publier : %VERSION%
echo.
set "NOTES="
set /p "NOTES=Nouveautes (une phrase, affichee sur les PC avant la mise a jour) : "
if "%NOTES%"=="" set "NOTES=Ameliorations et corrections."

:: L'exe publie est public : il ne contient pas l'adresse secrete du salon Discord.
set "TT_SANS_DISCORD=1"
call "%~dp0Construire.bat" nopause
if errorlevel 1 goto :fatal

:: Verifie que l'exe construit annonce bien cette version.
set "BUILT="
for /f %%v in ('"%~dp0TicketTwirling.exe" --version') do set "BUILT=%%v"
if not "%BUILT%"=="%VERSION%" (
    echo ERREUR : l'exe construit annonce la version "%BUILT%" au lieu de %VERSION%.
    goto :fatal
)

echo Publication sur GitHub...
gh release create "v%VERSION%" "%~dp0TicketTwirling.exe" "%~dp0Installer-TicketTwirling.exe" --repo %REPO% --title "TicketTwirling %VERSION%" --notes "%NOTES%"
if errorlevel 1 goto :fatal

echo.
echo Version %VERSION% publiee. Les PC la proposent via le bouton « Mettre a jour ».
pause
exit /b 0

:fatal
echo.
echo La publication a echoue. Lisez le message ci-dessus.
pause
exit /b 1
