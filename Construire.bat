@echo off
chcp 65001 >nul
title Construction de TicketTwirling.exe
cd /d "%~dp0"

:: ===========================================================================
::  A utiliser UNIQUEMENT apres une modification du code.
::  Pour vendre, Lancer-POS.bat suffit : il n'a besoin de rien d'autre.
::  Outils necessaires ici : Node.js (interface) et Rust (serveur).
:: ===========================================================================

where npm >nul 2>&1
if errorlevel 1 (
    echo ERREUR : Node.js est necessaire : https://nodejs.org/ ^(version LTS^)
    goto :fatal
)
where cargo >nul 2>&1
if errorlevel 1 (
    echo ERREUR : Rust est necessaire : https://rustup.rs/
    goto :fatal
)

echo [1/3] Construction de l'interface...
pushd "%~dp0frontend"
if not exist node_modules call npm install
if errorlevel 1 ( popd & goto :fatal )
call npm run build
if errorlevel 1 ( popd & goto :fatal )
popd

echo [2/3] Construction du serveur ^(l'interface est incluse dans l'exe^)...
pushd "%~dp0backend"
cargo build --release
if errorlevel 1 ( popd & goto :fatal )
popd

echo [3/3] Copie de TicketTwirling.exe et de l'installateur...
:: Meme programme : nomme ainsi, il installe l'application sur un PC.
copy /y "%~dp0backend\target\release\TicketTwirling.exe" "%~dp0Installer-TicketTwirling.exe" >nul
copy /y "%~dp0backend\target\release\TicketTwirling.exe" "%~dp0TicketTwirling.exe" >nul
if errorlevel 1 (
    echo ERREUR : copie impossible. L'application est peut-etre encore ouverte : fermez-la.
    goto :fatal
)

echo.
echo Termine : TicketTwirling.exe et Installer-TicketTwirling.exe sont a jour.
if /i not "%~1"=="nopause" pause
exit /b 0

:fatal
echo.
echo La construction a echoue. Lisez le message ci-dessus.
if /i not "%~1"=="nopause" pause
exit /b 1
