; Pemasang RustCMD. Rakit dengan rakit.ps1.

#define Exe "target\release\RustCMD.exe"
#define Versi RemoveFileExt(GetVersionNumbersString(Exe))

[Setup]
; Jangan diubah: Windows mengenali versi lama lewat AppId ini.
AppId={{6B0E2B0C-4C53-4C5E-9A57-3D1B7C1F52A8}
AppName=RustCMD
AppVersion={#Versi}
AppVerName=RustCMD {#Versi}
VersionInfoVersion={#Versi}
DefaultDirName={autopf}\RustCMD
; RustCMD berhak administrator, jadi tempatnya tidak boleh folder yang bisa
; ditulisi program biasa. Karena itu foldernya tidak ditawarkan untuk diubah.
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
UninstallDisplayIcon={app}\RustCMD.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=dist
OutputBaseFilename=RustCMD-Setup

[Files]
Source: "{#Exe}"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: desktop; Description: "Buat pintasan di Desktop"

[Icons]
Name: "{autoprograms}\RustCMD"; Filename: "{app}\RustCMD.exe"
Name: "{autodesktop}\RustCMD"; Filename: "{app}\RustCMD.exe"; Tasks: desktop

[Registry]
; Agar "rustcmd" bisa dipanggil lewat Win+R.
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\RustCMD.exe"; ValueType: string; ValueData: "{app}\RustCMD.exe"; Flags: uninsdeletekey

; Menu klik kanan pada folder, area kosong di dalam folder, dan drive.
; "%V\." dan bukan "%V", karena "C:\" akan merusak tanda kutipnya.
Root: HKLM; Subkey: "Software\Classes\Directory\shell\RustCMD"; ValueType: string; ValueData: "Buka RustCMD di sini"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\Directory\shell\RustCMD"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\RustCMD.exe"
Root: HKLM; Subkey: "Software\Classes\Directory\shell\RustCMD\command"; ValueType: string; ValueData: """{app}\RustCMD.exe"" /d ""%V\."""
Root: HKLM; Subkey: "Software\Classes\Directory\Background\shell\RustCMD"; ValueType: string; ValueData: "Buka RustCMD di sini"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\Directory\Background\shell\RustCMD"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\RustCMD.exe"
Root: HKLM; Subkey: "Software\Classes\Directory\Background\shell\RustCMD\command"; ValueType: string; ValueData: """{app}\RustCMD.exe"" /d ""%V\."""
Root: HKLM; Subkey: "Software\Classes\Drive\shell\RustCMD"; ValueType: string; ValueData: "Buka RustCMD di sini"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\Drive\shell\RustCMD"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\RustCMD.exe"
Root: HKLM; Subkey: "Software\Classes\Drive\shell\RustCMD\command"; ValueType: string; ValueData: """{app}\RustCMD.exe"" /d ""%V\."""

[Run]
Filename: "{app}\RustCMD.exe"; Description: "Buka RustCMD sekarang"; Flags: postinstall nowait skipifsilent runascurrentuser

[Messages]
SetupAppTitle=Pemasangan
SetupWindowTitle=Pemasangan - %1
UninstallAppTitle=Copot
UninstallAppFullTitle=Copot %1
ConfirmTitle=Konfirmasi
ExitSetupTitle=Keluar dari pemasangan
ExitSetupMessage=Pemasangan belum selesai. Jika keluar sekarang, RustCMD tidak terpasang.%n%nKeluar?
ButtonBack=< &Kembali
ButtonNext=&Lanjut >
ButtonInstall=&Pasang
ButtonCancel=Batal
ButtonYes=&Ya
ButtonNo=&Tidak
ButtonFinish=&Selesai
WizardSelectTasks=Pilihan tambahan
SelectTasksDesc=Apa lagi yang perlu dikerjakan?
SelectTasksLabel2=Pilih pekerjaan tambahan saat memasang [name], lalu klik Lanjut.
WizardReady=Siap memasang
ReadyLabel1=[name] siap dipasang di komputer ini.
ReadyLabel2a=Klik Pasang untuk melanjutkan, atau Kembali untuk mengubah pilihan.
ReadyLabel2b=Klik Pasang untuk melanjutkan.
ReadyMemoDir=Folder tujuan:
ReadyMemoTasks=Pilihan tambahan:
WizardPreparing=Menyiapkan pemasangan
PreparingDesc=Menyiapkan pemasangan [name] di komputer ini.
ApplicationsFound=Program berikut memakai file yang perlu diperbarui. Sebaiknya biarkan pemasang menutupnya.
ApplicationsFound2=Program berikut memakai file yang perlu diperbarui. Sebaiknya biarkan pemasang menutupnya, lalu membukanya lagi setelah selesai.
CloseApplications=&Tutup program itu otomatis
DontCloseApplications=&Jangan tutup program itu
WizardInstalling=Memasang
InstallingLabel=Tunggu, [name] sedang dipasang di komputer ini.
FinishedHeadingLabel=[name] sudah terpasang
FinishedLabelNoIcons=[name] sudah terpasang di komputer ini.
FinishedLabel=Buka RustCMD dari Start Menu, atau tekan Win+R lalu ketik rustcmd. Windows akan meminta izin administrator setiap kali RustCMD dibuka.
ClickFinish=Klik Selesai untuk menutup pemasang.
StatusClosingApplications=Menutup program...
StatusCreateDirs=Membuat folder...
StatusExtractFiles=Menyalin file...
StatusCreateIcons=Membuat pintasan...
StatusCreateRegistryEntries=Mendaftarkan RustCMD...
StatusSavingUninstall=Menyimpan data untuk pencopotan...
StatusRunProgram=Menyelesaikan pemasangan...
StatusRollback=Membatalkan perubahan...
ConfirmUninstall=Copot %1 dari komputer ini? Pengaturan dan tema Anda tetap disimpan.
UninstallStatusLabel=Tunggu, %1 sedang dicopot dari komputer ini.
UninstalledAll=%1 sudah dicopot dari komputer ini.
UninstalledMost=%1 sudah dicopot, tetapi sebagian file tidak bisa dihapus. Tutup RustCMD, lalu hapus sisanya sendiri.
WizardUninstalling=Status pencopotan
StatusUninstalling=Mencopot %1...
