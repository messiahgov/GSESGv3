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
    echo    GSE Settings Generator v3.0.0
    echo    ^(Experimental DLLs^)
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
echo    GSE Settings Generator v3.0.0
echo    ^(Experimental DLLs^)
echo ========================================
echo.
echo This uses the EXPERIMENTAL steam_api64.dll / steam_api.dll from the
echo bundled gbe_fork release instead of the regular ones. Use the plain
echo generate_settings.bat if you're not sure you need this.
echo.

set /p "gameAppID=Enter the game AppID (or game name): "

echo.
echo Running gsesg-v3.exe --experimental ...
echo.
"%~dp0gsesg-v3.exe" "!gameAppID!" --output "%~dp0_output\!gameAppID!" --experimental

echo.
echo ========================================
echo    Done! Output: _output\!gameAppID!
echo ========================================
echo.
pause
goto menu
