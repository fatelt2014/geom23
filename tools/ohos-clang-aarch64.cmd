@echo off
rem Linker wrapper for HarmonyOS aarch64 cross builds.
rem NDK root comes from OHOS_NDK, falling back to the default DevEco install path.
if "%OHOS_NDK%"=="" set "OHOS_NDK=D:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native"
set "CLANG=%OHOS_NDK%\llvm\bin\clang.exe"
if not exist "%CLANG%" goto :missing
"%CLANG%" --target=aarch64-unknown-linux-ohos --sysroot="%OHOS_NDK%\sysroot" %*
exit /b %ERRORLEVEL%

:missing
echo [ohos-clang] clang.exe not found. Set OHOS_NDK to the ...\openharmony\native directory. 1>&2
exit /b 1