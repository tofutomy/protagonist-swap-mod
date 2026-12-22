@echo off
setlocal
echo Protagonist Swap 2.4 + Vicki voice + instant wardrobe (PRIVATE) - install for Larp More Better
echo.
set "D=%~1"
if "%D%"=="" set /p "D=Drag your Larp More Better folder here (the one with bin\larp.exe) and press Enter: "
set "D=%D:"=%"
if not exist "%D%\bin\larp.exe" ( echo No bin\larp.exe in "%D%". Nothing changed. & pause & exit /b 1 )
tasklist /fi "imagename eq larp.exe" | find /i "larp.exe" >nul && ( echo Close the game first. Nothing changed. & pause & exit /b 1 )
tasklist /fi "imagename eq larp-znver5.exe" | find /i "larp-znver5.exe" >nul && ( echo Close the game first. Nothing changed. & pause & exit /b 1 )
if not exist "%D%\mods" mkdir "%D%\mods"
if exist "%D%\mods\protagonist-swap.dll" if not exist "%D%\mods\protagonist-swap.dll.before-private" ren "%D%\mods\protagonist-swap.dll" protagonist-swap.dll.before-private
set "S=%~dp0protagonist-swap.dll"
if not exist "%S%" ( echo protagonist-swap.dll not found next to this file. Download it from Releases. & pause & exit /b 1 )
copy /y "%S%" "%D%\mods\protagonist-swap.dll" >nul || ( echo Copy failed. & pause & exit /b 1 )
echo Done. Start Larp More Better; in F5 set Lucia = Vicki and Vicki voice = On.
echo Your old DLL is kept as mods\protagonist-swap.dll.before-private.
pause
