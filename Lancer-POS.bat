@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion
title Twirling POS
cd /d "%~dp0"

echo ============================================
echo   Twirling Club Belfortain - Point de Vente
echo ============================================
echo.
echo Verification de l'installation...
echo.

:: ===========================================================================
::  ETAPE 1 : Node.js (necessaire pour construire l'interface)
:: ===========================================================================
call :ensure_node
if errorlevel 1 goto :fatal

:: ===========================================================================
::  ETAPE 2 : Python (necessaire pour le serveur)
:: ===========================================================================
call :ensure_python
if errorlevel 1 goto :fatal

:: ===========================================================================
::  ETAPE 3 : Dependances de l'interface (npm install)
:: ===========================================================================
if not exist "%~dp0frontend\node_modules" (
    echo Installation des composants de l'interface ^(premiere fois, patientez^)...
    pushd "%~dp0frontend"
    call npm install
    set "NPM_ERR=!errorlevel!"
    popd
    if not "!NPM_ERR!"=="0" (
        echo ERREUR : echec de "npm install".
        goto :fatal
    )
) else (
    echo [OK] Composants de l'interface deja installes.
)

:: ===========================================================================
::  ETAPE 4 : Environnement Python + dependances (venv + pip)
:: ===========================================================================
if not exist "%~dp0backend\.venv\Scripts\python.exe" (
    echo Creation de l'environnement Python ^(premiere fois, patientez^)...
    pushd "%~dp0backend"
    python -m venv .venv
    if errorlevel 1 (
        echo ERREUR : impossible de creer l'environnement Python.
        popd
        goto :fatal
    )
    echo Installation des dependances du serveur...
    ".venv\Scripts\python.exe" -m pip install --upgrade pip >nul
    ".venv\Scripts\python.exe" -m pip install -r requirements.txt
    set "PIP_ERR=!errorlevel!"
    popd
    if not "!PIP_ERR!"=="0" (
        echo ERREUR : echec de l'installation des dependances Python.
        goto :fatal
    )
) else (
    echo Verification des dependances du serveur...
    "%~dp0backend\.venv\Scripts\python.exe" -c "import fastapi, uvicorn, sqlalchemy, qrcode, PIL" >nul 2>&1
    if errorlevel 1 (
        echo Mise a jour des dependances du serveur...
        "%~dp0backend\.venv\Scripts\python.exe" -m pip install -r "%~dp0backend\requirements.txt"
        if errorlevel 1 (
            echo ERREUR : echec de l'installation des dependances Python.
            goto :fatal
        )
    ) else (
        echo [OK] Dependances du serveur deja installees.
    )
)

echo.
echo [OK] Tout est installe.
echo.

:: ===========================================================================
::  Pare-feu : autorise le port 8000 (une seule fois, demande admin)
:: ===========================================================================
netsh advfirewall firewall show rule name="Twirling POS" >nul 2>&1
if errorlevel 1 (
    echo Premiere configuration du pare-feu pour l'acces telephone...
    powershell -Command "Start-Process netsh -ArgumentList 'advfirewall firewall add rule name=\"Twirling POS\" dir=in action=allow protocol=TCP localport=8000 profile=any' -Verb RunAs -Wait"
)

:: ===========================================================================
::  Construction de l'interface
:: ===========================================================================
echo Construction de l'interface ^(quelques secondes^)...
pushd "%~dp0frontend"
call npm run build
set "BUILD_ERR=!errorlevel!"
popd
if not "!BUILD_ERR!"=="0" (
    echo ERREUR : la construction a echoue.
    goto :fatal
)

:: ===========================================================================
::  Demarrage du serveur (interface + impression)
:: ===========================================================================
cd /d "%~dp0backend"
echo Demarrage du serveur...
start "POS Serveur" cmd /k ".venv\Scripts\python.exe -m uvicorn app.main:app --host 0.0.0.0 --port 8000"

echo Ouverture du navigateur dans 5 secondes...
timeout /t 5 /nobreak >nul
start "" http://localhost:8000

echo.
echo ============================================
echo  POS lance. NE FERMEZ PAS la fenetre noire
echo  "POS Serveur".
echo.
echo  Sur telephone (meme Wi-Fi) : scannez le QR
echo  dans Parametres ^> Configuration.
echo ============================================
echo.
echo Cette fenetre peut etre fermee.
pause
exit /b 0


:: ===========================================================================
::  SOUS-ROUTINES
:: ===========================================================================

:: --- Verifie/installe Node.js -----------------------------------------------
:ensure_node
where node >nul 2>&1
if not errorlevel 1 (
    echo [OK] Node.js detecte.
    exit /b 0
)
echo Node.js n'est pas installe. Installation automatique...
call :winget_install "OpenJS.NodeJS.LTS" "Node.js"
if errorlevel 1 exit /b 1
call :refresh_path
where node >nul 2>&1
if errorlevel 1 (
    echo.
    echo Node.js vient d'etre installe mais n'est pas encore visible.
    echo Veuillez FERMER cette fenetre et relancer Lancer-POS.bat.
    echo.
    pause
    exit /b 1
)
echo [OK] Node.js installe.
exit /b 0

:: --- Verifie/installe Python ------------------------------------------------
:ensure_python
python --version >nul 2>&1
if not errorlevel 1 (
    echo [OK] Python detecte.
    exit /b 0
)
echo Python n'est pas installe. Installation automatique...
call :winget_install "Python.Python.3.12" "Python"
if errorlevel 1 exit /b 1
call :refresh_path
python --version >nul 2>&1
if errorlevel 1 (
    echo.
    echo Python vient d'etre installe mais n'est pas encore visible.
    echo Veuillez FERMER cette fenetre et relancer Lancer-POS.bat.
    echo.
    pause
    exit /b 1
)
echo [OK] Python installe.
exit /b 0

:: --- Installe un paquet via winget (avec verification de winget) -------------
:: %1 = identifiant winget   %2 = nom lisible
:winget_install
where winget >nul 2>&1
if errorlevel 1 (
    echo.
    echo ERREUR : impossible d'installer %~2 automatiquement.
    echo "winget" n'est pas disponible sur cet ordinateur.
    echo Installez %~2 manuellement puis relancez Lancer-POS.bat :
    if "%~2"=="Node.js" echo   https://nodejs.org/  ^(version LTS^)
    if "%~2"=="Python"  echo   https://www.python.org/downloads/  ^(cochez "Add to PATH"^)
    echo.
    exit /b 1
)
winget install --id "%~1" -e --source winget --accept-package-agreements --accept-source-agreements
if errorlevel 1 (
    echo ERREUR : l'installation de %~2 a echoue.
    exit /b 1
)
exit /b 0

:: --- Recharge le PATH depuis le registre (apres une installation) -----------
:refresh_path
for /f "tokens=2,*" %%a in ('reg query "HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment" /v Path 2^>nul ^| findstr /i "Path"') do set "SYS_PATH=%%b"
for /f "tokens=2,*" %%a in ('reg query "HKCU\Environment" /v Path 2^>nul ^| findstr /i "Path"') do set "USR_PATH=%%b"
set "PATH=%SYS_PATH%;%USR_PATH%"
exit /b 0

:: --- Sortie en cas d'erreur bloquante ---------------------------------------
:fatal
echo.
echo Le lancement a ete interrompu. Lisez le message ci-dessus.
echo.
pause
exit /b 1
