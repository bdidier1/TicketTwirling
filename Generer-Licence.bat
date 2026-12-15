@echo off
chcp 65001 >nul
title Creer une cle d activation TicketTwirling
cd /d "%~dp0"

:: ===========================================================================
::  Cree la cle d activation d un PC (reserve a l auteur).
::  La personne vous envoie le « code PC » affiche par TicketTwirling ;
::  vous lui renvoyez la cle creee ici. Une cle ne marche que sur ce PC.
::  Tapez * a la place du code PC pour une cle UNIVERSELLE : elle active
::  n'importe quel PC, mais seulement jusqu'a la date limite choisie
::  (les PC deja actives continuent ensuite de fonctionner).
::
::  Necessite licence-cle-privee.txt (a cote de ce fichier) : ne le partagez
::  jamais et gardez-en une copie a l abri. Sans lui, plus de nouvelles cles.
:: ===========================================================================

if not exist "%~dp0licence-cle-privee.txt" (
    echo ERREUR : licence-cle-privee.txt est introuvable a cote de ce fichier.
    goto :fatal
)
set "EXE=%~dp0TicketTwirling.exe"
if not exist "%EXE%" set "EXE=%~dp0backend\target\release\TicketTwirling.exe"
if not exist "%EXE%" (
    echo ERREUR : TicketTwirling.exe est introuvable. Lancez d abord Construire.bat.
    goto :fatal
)

:again
echo.
set "CODE="
set "NOM="
set "DATE_MAX="
set /p "CODE=Code PC recu (XXXX-XXXX-XXXX-XXXX, ou * pour une cle universelle) : "
if "%CODE%"=="*" set /p "DATE_MAX=Activable jusqu'au (JJ/MM/AAAA) : "
set /p "NOM=Nom du club ou de la personne : "
set "KEY="
if "%CODE%"=="*" (
    for /f "delims=" %%k in ('"%EXE%" --generer-licence-universelle "%~dp0licence-cle-privee.txt" "%DATE_MAX%" %NOM%') do set "KEY=%%k"
) else (
    for /f "delims=" %%k in ('"%EXE%" --generer-licence "%~dp0licence-cle-privee.txt" "%CODE%" %NOM%') do set "KEY=%%k"
)
if not defined KEY (
    echo La cle n a pas pu etre creee : verifiez le code PC ^(ou la date^) et le nom.
    goto :again
)
if "%CODE%"=="*" set "CODE=universelle jusqu'au %DATE_MAX%"
echo.
echo Cle d activation pour %NOM% :
echo.
echo %KEY%
echo.
echo %KEY%| clip
echo ^(Copiee dans le presse-papiers : collez-la dans votre e-mail.^)
echo %date% %time:~0,5%  %CODE%  %NOM%  %KEY%>>"%~dp0licences-emises.txt"
echo.
set "AUTRE="
set /p "AUTRE=Creer une autre cle ? (o/N) : "
if /i "%AUTRE%"=="o" goto :again
exit /b 0

:fatal
echo.
pause
exit /b 1
