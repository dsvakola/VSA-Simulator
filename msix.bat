@echo off
setlocal
cd /d "%~dp0"
title VSA Simulator - MSIX package

echo.
echo  VSA Simulator - making the MSIX package for the Microsoft Store
echo  ----------------------------------------------------------------
echo  This builds the Store version of the program and packs it with its
echo  compilers. It takes several minutes. build.bat is not needed for it.
echo.

where cargo >nul 2>nul
if errorlevel 1 (
  echo  Rust is not installed. Install it from https://rustup.rs and run this file again.
  goto :fail
)
where corepack >nul 2>nul
if errorlevel 1 (
  echo  Node.js is not installed. Install it from https://nodejs.org and run this file again.
  goto :fail
)

rem The newest Windows SDK tools (makeappx, makepri).
set "SDK="
for /f "delims=" %%d in ('dir /b /ad /o-n "%ProgramFiles(x86)%\Windows Kits\10\bin\10.*" 2^>nul') do (
  if not defined SDK if exist "%ProgramFiles(x86)%\Windows Kits\10\bin\%%d\x64\makeappx.exe" set "SDK=%ProgramFiles(x86)%\Windows Kits\10\bin\%%d\x64"
)
if not defined SDK (
  echo  The Windows SDK is not installed ^(makeappx.exe was not found^).
  goto :fail
)

for /f "tokens=2 delims=:, " %%v in ('findstr /c:"\"version\"" src-tauri\tauri.conf.json') do set "VERSION=%%~v"
set "MSIXVER=%VERSION%.0"
echo  Version %MSIXVER%
echo.

rem pnpm comes with Node.js through Corepack (the same as in build.bat).
set "COREPACK_ENABLE_DOWNLOAD_PROMPT=0"
set "npm_config_update_notifier=false"
where pnpm >nul 2>nul
if errorlevel 1 (
  if not exist "%LOCALAPPDATA%\VSA-pnpm" mkdir "%LOCALAPPDATA%\VSA-pnpm"
  call corepack enable --install-directory "%LOCALAPPDATA%\VSA-pnpm" pnpm
  if errorlevel 1 goto :fail
  set "PATH=%LOCALAPPDATA%\VSA-pnpm;%PATH%"
)

echo  Installing or updating the build tools...
call pnpm install --frozen-lockfile --config.confirmModulesPurge=false
if errorlevel 1 goto :fail

rem The Store version has its compilers as files in the package, not inside the EXE.
call pnpm tauri build --no-bundle --features store
if errorlevel 1 goto :fail

echo.
echo  Making the package...
set "LAYOUT=target\msix\layout"
if exist "target\msix" rmdir /s /q "target\msix"
mkdir "%LAYOUT%\Assets"
copy /y "target\release\vsa-simulator.exe" "%LAYOUT%\" >nul || goto :fail
rem This EXE works only inside the package, so it does not stay in the build folder.
del /q "target\release\vsa-simulator.exe"
for %%f in (LICENSE NOTICE THIRD-PARTY-NOTICES.txt PRIVACY.md) do copy /y "%%f" "%LAYOUT%\" >nul || goto :fail
copy /y "msix\Assets\*.png" "%LAYOUT%\Assets\" >nul || goto :fail
powershell -NoProfile -Command "(Get-Content -Raw 'msix\AppxManifest.xml').Replace('@VERSION@','%MSIXVER%') | Set-Content -NoNewline -Encoding UTF8 '%LAYOUT%\AppxManifest.xml'" || goto :fail

rem resources.pri lets Windows pick the right image size for each screen.
"%SDK%\makepri.exe" createconfig /cf "target\msix\priconfig.xml" /dq en-US /pv 10.0.0 /o >nul || goto :fail
rem One resources.pri holding every image size (split files are for bundles only).
powershell -NoProfile -Command "$x=[xml](Get-Content -Raw 'target\msix\priconfig.xml'); foreach($n in @($x.SelectNodes('//packaging'))){ [void]$n.ParentNode.RemoveChild($n) }; $x.Save((Resolve-Path 'target\msix\priconfig.xml').Path)" || goto :fail
"%SDK%\makepri.exe" new /pr "%LAYOUT%" /cf "target\msix\priconfig.xml" /mn "%LAYOUT%\AppxManifest.xml" /of "%LAYOUT%\resources.pri" /o >nul || goto :fail

rem The compilers come last: makepri must not read their thousands of files.
echo  Adding the compilers...
cargo run --quiet --release -p vra-build --example store_compilers -- src-tauri\compilers "%LAYOUT%"
if errorlevel 1 goto :fail

echo  Packing...
if not exist Release mkdir Release
set "OUT=Release\VSA-Simulator-%MSIXVER%.msix"
"%SDK%\makeappx.exe" pack /o /h SHA256 /d "%LAYOUT%" /p "%OUT%" >nul || goto :fail

echo  Done. Upload this file in Partner Center ^(Packages^):
echo    %OUT%
echo  It is not signed: the Microsoft Store signs it.
echo.
pause
exit /b 0

:fail
echo.
echo  The MSIX package was not made. Please read the messages above.
pause
exit /b 1
