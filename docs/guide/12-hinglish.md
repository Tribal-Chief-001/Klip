# Klip — Hinglish quick guide (aasaan bhasha mein)

Klip kya hai? Ek device pe copy karo, doosre pe paste karo. Files aur folders bhi bhej sakte ho. Sab kuch encrypted hai, koi account nahi, koi cloud nahi.

> Yeh **alpha** software hai. Kaam karta hai, par abhi naya hai. Linux + Android sabse zyada test hua hai; Mac aur Windows sirf automatic test machine pe test hue hain, kisi asli Mac/PC pe nahi.

## 3 step, har device pe

1. **Install** karo (computer pe program, phone pe app).
2. **Link** karo (sirf ek baar): ek device QR dikhata hai, doosra scan karta hai, pehle device pe `y` dabake approve karte ho.
3. **Use** karo: copy karo, doosre pe paste karo.

**Zaroori:** dono devices **ek saath on aur online** hone chahiye. Agar doosra device band hai to copy baad mein nahi pahunchegi (koi mailbox nahi hai).

## Phone (Android)

1. Phone pe direct download tap karo: [**`Klip-Android.apk`**](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android.apk) (~13.6 MB, 64-bit) — ya sab releases dekho: <https://github.com/Tribal-Chief-001/Klip/releases>.
2. Kholo → "Install unknown apps" allow karo → **Install**. Play Protect bole to **More details → Install anyway**.
3. Klip kholo → upar **Setup** dabao. Yeh bahut zaroori hai: Notifications allow karo, **Unrestricted battery use** do, aur apne phone brand (Vivo/Xiaomi/Oppo/Samsung…) ka auto-start on karo. Warna screen band hone pe Android Klip ko band kar dega.

## Laptop / PC (sirf 1 command)

**Linux & Mac (Apple chip M1/M2/M3/M4)**
```bash
curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash
```
Yeh SHA-256 verify karta hai, binary install karta hai, PATH set karta hai, login auto-start service + tray icon turant chalu kar deta hai (Mac pe quarantine flag bhi hata deta hai). Mac pe "Allow incoming connections" aaye to **Allow** dabao. Poori detail: [Linux guide](01-linux.md) · [macOS guide](02-macos.md).

**Windows (PowerShell — 1 command)**
```powershell
irm https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.ps1 | iex
```
Ya bina terminal ke seedha [**`Klip-Setup-0.13.0.exe`**](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Setup-0.13.0.exe) run karo. SmartScreen bole to **More info → Run anyway**. Firewall poochhe to **Private networks → Allow**. Poori detail: [Windows guide](03-windows.md).

*(Uninstall karna ho? Linux/Mac: same `install.sh` command ke end mein `bash -s -- --uninstall`. Windows: `install.ps1` ke saath `-Uninstall`.)*

## Link karna (ek baar)

1. Computer pe: `klip pair` → QR code aata hai. **Window khuli rakho** (2 minute chalta hai, ek baar).
2. Phone pe: Klip → **Add a device** → **Scan a code** → QR scan karo. (Camera na chale to **Paste a ticket**.)
3. Computer pe sawal aayega "wants to pair … Approve?" → fingerprint match karo → `y` dabao.
4. Ho gaya. Test: ek word copy karo, doosre pe paste karo.

Detail: [Link guide](05-link-devices.md).

## Roz ka use

| Kya karna hai | Kaise |
|---|---|
| Computer se phone pe text | Bas copy karo, phone pe paste karo |
| Phone se computer pe text | **Share → Klip**, ya Klip tile, ya notification ka **Send clipboard** button (Android khud copy nahi dekhne deta) |
| Computer ki image bhejna | Copy karo, phir tray menu → "Send the last copied image", ya `klip share` |
| Computer se file | `klip send-file report.pdf` |
| Computer se folder | `klip send-file ~/Pictures/Trip` |
| Phone se file | Share → **Send as a file with Klip** |
| Phone se folder | Klip → **Send a folder** |
| Mili hui files kahan | `Downloads/Klip` |
| Kuch der ke liye roko | `klip pause 600`, wapas: `klip resume` |
| Device hatao | `klip unpair "Pixel 8"` |

Detail: [Everyday use](06-daily-use.md).

## Kuch gadbad ho to

1. `klip status` chalao — device hara (connected) hai?
2. Phone ka **Setup** poora karo (battery Unrestricted).
3. Dono devices ke paas internet hai? Ya same Wi-Fi pe `"relay": "lan"` try karo.
4. [Troubleshooting](10-troubleshooting.md) mein apna symptom dhundho, ya [FAQ](09-faq.md) padho.
5. Phir bhi nahi chala to [GitHub issue](https://github.com/Tribal-Chief-001/Klip/issues) kholo — apna system, kaunsa step, exact message, aur `daemon.log` ki last lines likho. **Ticket (`klip1…`) ya `keystore.json` kabhi mat paste karo.**

← [Guide start](README.md)
