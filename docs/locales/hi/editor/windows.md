# Windows

Windows वर्तमान में समुदाय-समर्थित (community-supported) है।

## आवश्यकताएँ

* **OS**: Windows 10 या बाद का संस्करण (x86_64)।
* **GPU**: अद्यतन NVIDIA ड्राइवरों के साथ एक संगत NVIDIA GPU (Turing से Blackwell तक; GTX 900+ भी काम कर सकता है)।

## इंस्टॉल करें

### WinGet

[WinGet](https://aka.ms/getwinget) इंस्टॉल होने पर इसे PowerShell में चलाएँ।

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

पहली बार उपयोग करने पर, उसी Windows खाते से एडमिनिस्ट्रेटर प्रॉम्प्ट को स्वीकृति दें।
[सेटअप स्क्रिप्ट](https://shrimply.pages.dev/install.ps1) इस कंप्यूटर पर भरोसा करने और
Shrimply स्रोत पंजीकृत करने से पहले कैटलॉग प्रमाणपत्र के SHA-256 की जाँच करती है।
इसके बाद WinGet आपके खाते के लिए Shrimply Dev इंस्टॉल करता है। `shrimply` चलाने के लिए
एक नया टर्मिनल खोलें।

Shrimply Dev को अपडेट करने के लिए, चलाएँ

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### पोर्टेबल ZIP

[GitHub Releases](https://github.com/soirihiroka/shrimply/releases) से Windows ZIP
डाउनलोड करें, उसे एक्सट्रैक्ट करें, और `shrimply.exe` चलाएँ।
