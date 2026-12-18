@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion

set "KEYFILE=%~dp0api_key.txt"

set "STEAM_API_KEY="
if exist "%KEYFILE%" (
    set /p STEAM_API_KEY=<"%KEYFILE%"
)

if "!STEAM_API_KEY!"=="" (
    cls
    echo ========================================
    echo    GSE-Gen v3.0.0 - Config Generator
    echo ========================================
    echo.
    echo No Steam Web API key found in api_key.txt.
    echo Get one for free at: https://steamcommunity.com/dev/apikey
    echo.
    set /p "STEAM_API_KEY=Enter your Steam Web API key: "
    if "!STEAM_API_KEY!"=="" (
        echo.
        echo No key entered, aborting.
        pause
        exit /b 1
    )
    >"%KEYFILE%" echo !STEAM_API_KEY!
    echo.
    echo Saved to api_key.txt - you won't be asked again.
    pause
)

:menu
cls
echo ========================================
echo    GSE-Gen v3.0.0 - Config Generator
echo ========================================
echo.

set /p "gameAppID=Enter the game AppID (or game name): "

echo.
echo Running gse-gen-v3.exe...
echo.
"%~dp0gse-gen-v3.exe" "!gameAppID!" --output "%~dp0_output\!gameAppID!"

echo.
echo ========================================
echo    Done! Output: _output\!gameAppID!
echo ========================================
echo.
pause
goto menu
