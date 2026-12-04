@echo off
chcp 65001 > nul
cd /d "%~dp0"

net session >nul 2>&1
if %errorlevel%==0 (
    if exist "%~dp0gui\target\release\ZapretGUI.exe" (
        taskkill /F /IM ZapretGUI.exe >nul 2>&1
        timeout /t 1 /nobreak >nul
        copy /Y "%~dp0gui\target\release\ZapretGUI.exe" "%~dp0ZapretGUI.exe" >nul 2>&1
    )
    start "" "%~dp0ZapretGUI.exe"
) else (
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
)
