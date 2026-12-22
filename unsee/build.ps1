# Build viberdb-unsee.exe on Windows with MSVC against a Qt 6 SDK; at run time it uses the Qt DLLs of Viber
# (viberdb puts the Viber directory first in PATH).
#   powershell -File unsee\build.ps1 [VIBER_DIR [OUTPUT]]   defaults: %LOCALAPPDATA%\Viber, unsee\build\viberdb-unsee.exe
# (VIBER_DIR is not needed to build; it is accepted for the same arguments as build.sh)
# QT_DIR is the SDK (default: the newest C:\Qt\6.*\msvc2022_64). Use the oldest Qt among the supported
# Viber versions (Viber 27 ships Qt 6.10, Viber 29 Qt 6.11; Qt is backward compatible), e.g.
#   aqt install-qt windows desktop 6.10.2 win64_msvc2022_64 --outputdir C:\Qt --archives qtbase
# Needs Visual Studio or the Build Tools with the C++ workload (found with vswhere).
param(
    [string]$Viber = "$env:LOCALAPPDATA\Viber",
    [string]$Out = "$PSScriptRoot\build\viberdb-unsee.exe"
)
$ErrorActionPreference = 'Stop'

$qt = $env:QT_DIR
if (-not $qt) {
    $qt = Get-ChildItem 'C:\Qt\6.*\msvc2022_64' -Directory -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Parent.Name } | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $qt -or -not (Test-Path "$qt\lib\Qt6Core.lib")) {
    throw 'Qt 6 SDK not found (set QT_DIR or: aqt install-qt windows desktop 6.10.2 win64_msvc2022_64 --outputdir C:\Qt --archives qtbase)'
}

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) {
    & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
if (-not $vs) { throw 'MSVC not found: install Visual Studio Build Tools with the C++ workload' }

$Out = [IO.Path]::GetFullPath($Out)
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
$obj = Join-Path ([IO.Path]::GetTempPath()) ('viberdb-unsee_' + [guid]::NewGuid())
New-Item -ItemType Directory $obj | Out-Null

# cl needs the environment of vcvars64.bat: run both in one cmd script. The paths go through environment
# variables, which cmd keeps in Unicode; written into the script they would pass through a code page and
# break on a non-ASCII user name (C:\Users\Максим\...).
$env:VDB_VCVARS = "$vs\VC\Auxiliary\Build\vcvars64.bat"
$env:VDB_QT = $qt
$env:VDB_SRC = "$PSScriptRoot\unsee.cpp"
$env:VDB_OBJ = "$obj\\"   # the doubled backslash keeps the closing quote of /Fo"..." a quote
$env:VDB_OUT = $Out
$cmdFile = Join-Path $obj 'build.cmd'
@'
@echo off
call "%VDB_VCVARS%" >nul || exit /b 1
cl /nologo /std:c++17 /O2 /EHsc /MD /Zc:__cplusplus /permissive- ^
  /I"%VDB_QT%\include" /I"%VDB_QT%\include\QtCore" /I"%VDB_QT%\include\QtSql" ^
  "%VDB_SRC%" /Fo"%VDB_OBJ%" /Fe"%VDB_OUT%" ^
  /link /LIBPATH:"%VDB_QT%\lib" Qt6Core.lib Qt6Sql.lib
'@ | Set-Content -Encoding ascii $cmdFile
cmd /c $cmdFile
$rc = $LASTEXITCODE
Remove-Item -Recurse -Force $obj
if ($rc) { throw "cl failed ($rc)" }
$Out
