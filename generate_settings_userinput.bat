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
    echo    ^(Custom User Input^)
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
echo    ^(Custom User Input^)
echo ========================================
echo.

set /p "gameAppID=Enter the game AppID (or game name): "

echo.
echo The next 4 are all optional. Leave any of them empty and press Enter
echo to keep the default from templates/configs.user.ini.
echo.
set /p "userAccountName=Account name (default: gse_user): "
set /p "userSteamID=SteamID64 (default: 76561197960287930): "
set /p "userLanguage=Language, e.g. english/german (default: english): "
set /p "userIpCountry=IP country, e.g. US/DE (default: US): "

set "EXTRA_ARGS="
if not "!userAccountName!"=="" set "EXTRA_ARGS=!EXTRA_ARGS! --username "!userAccountName!""
if not "!userSteamID!"=="" set "EXTRA_ARGS=!EXTRA_ARGS! --steamid "!userSteamID!""
if not "!userLanguage!"=="" set "EXTRA_ARGS=!EXTRA_ARGS! --language "!userLanguage!""
if not "!userIpCountry!"=="" set "EXTRA_ARGS=!EXTRA_ARGS! --ip-country "!userIpCountry!""

echo.
echo Running gsesg-v3.exe...
echo.
"%~dp0gsesg-v3.exe" "!gameAppID!" --output "%~dp0_output\!gameAppID!" !EXTRA_ARGS!

echo.
echo ========================================
echo    Done! Output: _output\!gameAppID!
echo ========================================
echo.
pause
goto menu
