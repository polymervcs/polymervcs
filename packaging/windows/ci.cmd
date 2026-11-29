@echo off
rem Runs ci.sh in a Visual Studio x64 environment, in the Windows container that container.ps1 starts.
rem Usage: ci.cmd server|client...
call C:\BuildTools\Common7\Tools\VsDevCmd.bat -arch=amd64 -host_arch=amd64 -no_logo
if errorlevel 1 exit /b 1
C:\Git\bin\bash.exe "%~dp0ci.sh" %*
