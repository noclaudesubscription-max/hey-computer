@echo off
rem Riri build environment: portable MSVC on D: (no VS install), Windows SDK read from C:, temp on D:
set "TEMP=D:\Claude Code\tmp"
set "TMP=D:\Claude Code\tmp"
set "MSVC=D:\Claude Code\msvc\VC\VC\Tools\MSVC\14.44.35207"
set "WK=C:\Program Files (x86)\Windows Kits\10"
set "WKV=10.0.22621.0"
set "PATH=%MSVC%\bin\Hostx64\x64;%WK%\bin\%WKV%\x64;%PATH%"
set "INCLUDE=%MSVC%\include;%WK%\Include\%WKV%\ucrt;%WK%\Include\%WKV%\um;%WK%\Include\%WKV%\shared;%WK%\Include\%WKV%\winrt"
set "LIB=%MSVC%\lib\x64;%WK%\Lib\%WKV%\ucrt\x64;%WK%\Lib\%WKV%\um\x64"
set "CARGO_BUILD_JOBS=1"
set "CARGO_PROFILE_DEV_DEBUG=0"
cd /d "D:\Claude Code\RIri Desktop Agent\src-tauri"
%*
