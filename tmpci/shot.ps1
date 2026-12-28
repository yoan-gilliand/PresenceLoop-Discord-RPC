$ErrorActionPreference='Continue'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public struct PT{public int X;public int Y;} public class U{[DllImport("user32.dll")]public static extern bool SetCursorPos(int x,int y);[DllImport("user32.dll")]public static extern void mouse_event(uint f,uint x,uint y,uint d,UIntPtr e);[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr h,ref PT p);[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int hh,uint f);}'
[U]::SetProcessDPIAware() | Out-Null
gcc tmpci/fake.c -o tmpci/fake.exe
$raw='https://raw.githubusercontent.com/yoan-gilliand/PresenceLoop-Discord-RPC/redesign/tmpci'
$d="$env:APPDATA\PresenceLoop"; New-Item -ItemType Directory -Force $d | Out-Null
$c=[IO.File]::ReadAllText("tmpci/cfg.ini").Replace('http://127.0.0.1:8099',$raw).Replace('time=7','time=3').Replace('language=2','language=1')
[IO.File]::WriteAllText("$d\PresenceLoop.ini",$c)
Start-Process tmpci/fake.exe -ArgumentList ok -RedirectStandardOutput tmpci/d.log -WindowStyle Hidden
Start-Sleep 2
Start-Process target/x86_64-pc-windows-gnu/release/PresenceLoop.exe
Start-Sleep 9
$h=[U]::FindWindow('PresenceLoop-',[NullString]::Value)
[U]::SetWindowPos($h,[IntPtr]::Zero,5,5,0,0,1) | Out-Null
$p=New-Object PT; [U]::ClientToScreen($h,[ref]$p) | Out-Null
"EXE $((Get-Item target/x86_64-pc-windows-gnu/release/PresenceLoop.exe).Length)"
"client at $($p.X) $($p.Y)"
function Click($x,$y){[U]::SetCursorPos($p.X+$x,$p.Y+$y)|Out-Null;Start-Sleep -m 150;[U]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[U]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -m 900}
$enc=[System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders()|?{$_.MimeType -eq 'image/jpeg'}
$q=New-Object System.Drawing.Imaging.EncoderParameters 1; $q.Param[0]=New-Object System.Drawing.Imaging.EncoderParameter([System.Drawing.Imaging.Encoder]::Quality,[long]96)
function Shot($n){[U]::SetCursorPos($p.X+655,$p.Y+606)|Out-Null;Start-Sleep -m 700;$b=New-Object System.Drawing.Bitmap 987,610;$g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($p.X,$p.Y,0,0,$b.Size);$m=New-Object IO.MemoryStream;$b.Save($m,$enc,$q);"PIC win-$n "+[Convert]::ToBase64String($m.ToArray())}
Shot window
Click 800 303; Start-Sleep 1; Shot picture; Click 655 20
Click 480 255; Shot text; Click 655 20
Click 800 375; Shot timer; Click 655 20
Click 110 235; Start-Sleep 1; Click 800 327; Shot buttons; Click 655 20; Click 800 363; Shot when; Click 655 20
Shot second
Click 190 567; Start-Sleep 1; Shot settings
Get-Content tmpci/d.log -Encoding UTF8 | Select -First 9
