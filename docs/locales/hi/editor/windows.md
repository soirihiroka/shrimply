# Windows

Windows बिल्ड समुदाय-समर्थित हैं।

## आवश्यकताएँ

- **OS:** Windows 10 या बाद का संस्करण (x86-64)।
- **GPU:** अद्यतन NVIDIA ड्राइवरों के साथ NVIDIA GPU (Turing से Blackwell तक; GTX 900+ भी काम कर सकता है)।
- **पैकेज मैनेजर:** [WinGet](https://aka.ms/getwinget) (Windows App Installer के साथ शामिल)।

## WinGet से इंस्टॉल करें

Shrimply WinGet स्रोत पंजीकृत करने और Shrimply Dev इंस्टॉल करने के लिए
PowerShell में सेटअप स्क्रिप्ट चलाएँ:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

पहली बार इंस्टॉल करते समय उसी Windows खाते से एडमिनिस्ट्रेटर प्रॉम्प्ट को स्वीकृति
दें, फिर `shrimply` का उपयोग करने के लिए एक नया टर्मिनल खोलें।

नवीनतम बिल्ड पर अपडेट करने के लिए:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### पोर्टेबल आर्काइव

वैकल्पिक रूप से, [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)
से Windows `.zip` आर्काइव डाउनलोड करें, उसे एक्सट्रैक्ट करें, और `shrimply.exe`
चलाएँ।
