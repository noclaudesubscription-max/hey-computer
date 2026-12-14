@echo off
rem Builds the Riri installer with every cache/tool download kept on D:
set "LOCALAPPDATA=D:\Claude Code\tmp\localappdata"
set "CARGO_PROFILE_RELEASE_LTO=false"
set "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8"
call "%~dp0env.cmd" "%~dp0..\node_modules\.bin\tauri.cmd" build
