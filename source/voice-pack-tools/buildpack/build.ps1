# build.ps1 - compiles buildpack.exe (x64) with the .NET Framework 4.x C# compiler on this PC.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
& C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /optimize+ /platform:x64 /target:exe /out:"$here\buildpack.exe" "$here\buildpack.cs"
if ($LASTEXITCODE -ne 0) { throw "csc failed ($LASTEXITCODE)" }
Get-Item "$here\buildpack.exe" | Select-Object FullName, Length, LastWriteTime
