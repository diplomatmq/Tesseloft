# Interact only with the packaged process we start, always with a fresh profile.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$testDir = Join-Path $PWD ('.run\smoke-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testDir | Out-Null
Expand-Archive -LiteralPath dist/Tesseloft-offline-0.7.0-x64-portable.zip -DestinationPath $testDir
if ((Get-ChildItem -File $testDir).Count -ne 1) {throw 'Core archive must contain only Tesseloft.exe'}
Expand-Archive -LiteralPath dist/Tesseloft-local-store.zip -DestinationPath $testDir
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class VeyraWindowTest {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr hwnd,out int pid);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd,out RECT r);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [StructLayout(LayoutKind.Sequential)] public struct RECT {public int x,y,w,h;}
}
"@
if ([VeyraWindowTest]::FindWindow("Veyra.Main.1","Tesseloft") -ne 0){throw "Exit the existing Veyra instance first."}
$oldContext=[VeyraWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
$oldAppData=$env:LOCALAPPDATA
$hwnd=[IntPtr]::Zero
try {
 $env:LOCALAPPDATA=$testDir
 $process=Start-Process -FilePath (Join-Path $testDir 'Tesseloft.exe') -WindowStyle Hidden -PassThru
 $env:LOCALAPPDATA=$oldAppData
 for ($i=0;$i -lt 80;$i++){
  $h=[VeyraWindowTest]::FindWindow('Veyra.Main.1','Tesseloft')
  $owner=0
  if($h -ne 0) {
   [void][VeyraWindowTest]::GetWindowThreadProcessId($h,[ref]$owner)
   if($owner -eq $process.Id){$hwnd=$h;break}
  }
  Start-Sleep -Milliseconds 100
 }
 if($hwnd -eq 0){throw "No window in our process"}
 Start-Sleep -Seconds 2
 $r=New-Object VeyraWindowTest+RECT
 [void][VeyraWindowTest]::GetClientRect($hwnd,[ref]$r)
 $s=[math]::Min([VeyraWindowTest]::GetDpiForWindow($hwnd)/96.0,[math]::Min($r.w/992.0,$r.h/562.0))
 $right=$r.w/$s-32
 $profile=Join-Path $testDir 'Veyra-Test\profile.json'
 function Read-VeyraProfile { Get-Content -Raw -Encoding UTF8 -LiteralPath $profile | ConvertFrom-Json }
 function Invoke-VeyraClick([double]$x,[double]$y){
  $pos=([int]($x*$s) -bor ([int]($y*$s) -shl 16))
  [void][VeyraWindowTest]::PostMessage($hwnd,513,[IntPtr]1,[IntPtr]$pos)
  [void][VeyraWindowTest]::PostMessage($hwnd,514,[IntPtr]0,[IntPtr]$pos)
  Start-Sleep -Milliseconds 650
 }
 if((Read-VeyraProfile).plugins.cursortails){throw 'Unexpected initial module'}
 Invoke-VeyraClick 80 174
 Invoke-VeyraClick 372 362
 for($i=0;$i -lt 120;$i++){
  if ((Read-VeyraProfile).plugins.cursortails){break}
  Start-Sleep -Milliseconds 100
 }
 if((Read-VeyraProfile).plugins.cursortails.version -ne '0.6.2'){throw 'Store install failed'}
 Invoke-VeyraClick 89 214
 Invoke-VeyraClick ($right-47) 144
 Start-Sleep -Milliseconds 650
 if(!(Read-VeyraProfile).plugins.cursortails.enabled){throw 'Enable failed'}
 Invoke-VeyraClick 555 270
 $panelWidth=($right-264)*0.64-28
 foreach($pet in @(1,2,0,3,4,5)){
  Invoke-VeyraClick ($right-$panelWidth*(1-(0.5+$pet)/6)) 294
  if ((Read-VeyraProfile).plugins.cursortails.values.pet -ne $pet) {throw "3D pet selection failed at $pet"}
 }
 Invoke-VeyraClick ($right-$panelWidth*0.15) 122
 Invoke-VeyraClick ($right-22) 345
 if ((Read-VeyraProfile).plugins.cursortails.values.sleep){throw 'Behavior group failed'}
 Invoke-VeyraClick ($right-$panelWidth*0.83) 122
 Invoke-VeyraClick ($right-22) 188
 if((Read-VeyraProfile).plugins.cursortails.values.pet_on){throw 'Live toggle failed'}
 Invoke-VeyraClick 89 214
 Invoke-VeyraClick ($right-47) 144
 if((Read-VeyraProfile).plugins.cursortails.enabled){throw 'Disable failed'}
 Invoke-VeyraClick 80 344
 Invoke-VeyraClick ($right-44) 144
 if(!(Read-VeyraProfile).light){throw 'Theme failed'}
 [void][VeyraWindowTest]::PostMessage($hwnd,16,[IntPtr]0,[IntPtr]0)
 Start-Sleep -Milliseconds 500
 if ($process.HasExited){throw 'Close did not minimize to tray'}
 "PASS portable ZIP, separate store ZIP, installed from GUI, enable, selected all six 3D pets, behavior tab, live setting, disable, theme, close to tray. Client $($r.w)x$($r.h), scale $s." | Tee-Object -FilePath docs/smoke.txt
} finally {
 $env:LOCALAPPDATA=$oldAppData
 [void][VeyraWindowTest]::SetThreadDpiAwarenessContext($oldContext)
 if ($hwnd -ne 0 -and !$process.HasExited){
  [void][VeyraWindowTest]::PostMessage($hwnd,22,[IntPtr]1,[IntPtr]0)
  [void]$process.WaitForExit(5000)
 }
}
