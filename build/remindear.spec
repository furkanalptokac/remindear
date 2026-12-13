Name:           remindear
Version:        %{remindear_version}
Release:        1
Summary:        Recurring reminders in the desktop system tray
License:        MIT
URL:            https://github.com/furkanalptokac/remindear

# dlopen() dependencies are invisible to RPM's automatic ELF dependency scanner.
Requires:       (libayatana-appindicator3.so.1()(64bit) or libappindicator3.so.1()(64bit))

%description
Remindear schedules recurring reminders and displays native desktop notifications.

%install
mkdir -p "%{buildroot}"
cp -a "%{payload}/usr" "%{buildroot}/"

%files
/usr/bin/remindear
/usr/share/applications/remindear.desktop
/usr/share/icons/hicolor/scalable/apps/remindear.svg
%license /usr/share/doc/remindear/copyright
