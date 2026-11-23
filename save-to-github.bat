@echo off
rem Tickvane: save the project to the private GitHub repository (double-click this file).
cd /d "%~dp0"
where git >nul 2>nul
if errorlevel 1 (
  echo Git is not installed. Install it from https://git-scm.com/download/win
  echo then close this window and double-click this file again.
  pause
  exit /b 1
)
if not exist ".git" git init
git config user.name "russellcustomdesign"
git config user.email "russellcustomdesign@users.noreply.github.com"
set "MSG="
set /p MSG="What changed? (Enter = Tickvane update): "
if "%MSG%"=="" set "MSG=Tickvane update"
git add .
git commit -m "%MSG%"
git branch -M main
git remote get-url origin >nul 2>nul
if errorlevel 1 git remote add origin https://github.com/russellcustomdesign/tickvane.git
echo.
echo Sending to GitHub... (first time: a sign-in window opens - choose "Sign in with your browser")
git push -u origin main
if errorlevel 1 (
  echo.
  echo ===== FAILED: send a screenshot of this window =====
) else (
  echo.
  echo ===== DONE: open https://github.com/russellcustomdesign/tickvane =====
)
pause
