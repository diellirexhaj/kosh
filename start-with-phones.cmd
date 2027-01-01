@echo off
cd /d "%~dp0"
title Kosh
rem Phones and trackers in the same network can connect. Windows may ask for permission once.
kosh.exe --open --lan
pause
