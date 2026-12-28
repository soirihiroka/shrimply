# Android

## आवश्यकताएँ

- **OS:** Android 13 या बाद का संस्करण।
- **हार्डवेयर:** Vulkan 1.1 और Android Vulkan हार्डवेयर फ़ीचर लेवल 1 वाला 64-बिट ARM (`arm64-v8a`) डिवाइस।
- **पैकेज मैनेजर:** [Obtainium](https://obtainium.imranr.dev) (स्वचालित अपडेट के लिए GitHub Releases को ट्रैक करता है)।

## Obtainium से इंस्टॉल करें

1. अपने डिवाइस पर [Obtainium](https://obtainium.imranr.dev) इंस्टॉल करें।
2. [Obtainium में Shrimply Tumbleweed जोड़ें](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Afalse%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) खोलें और `main` से रोलिंग बिल्ड इंस्टॉल करने के लिए **जोड़ें** पर टैप करें।
3. वैकल्पिक रूप से `dev` से सक्रिय विकास बिल्ड को साथ-साथ (`dev.shrimply.app.dev`) इंस्टॉल करने के लिए [Obtainium में Shrimply Dev जोड़ें](https://apps.obtainium.imranr.dev/redirect?r=obtainium://app/%7B%22id%22%3A%22dev.shrimply.app.dev%22%2C%22url%22%3A%22https%3A%2F%2Fgithub.com%2Fsoirihiroka%2Fshrimply%22%2C%22author%22%3A%22soirihiroka%22%2C%22name%22%3A%22Shrimply%20Dev%22%2C%22additionalSettings%22%3A%22%7B%5C%22includePrereleases%5C%22%3Atrue%2C%5C%22fallbackToOlderReleases%5C%22%3Atrue%2C%5C%22includeZips%5C%22%3Atrue%2C%5C%22apkFilterRegEx%5C%22%3A%5C%22shrimply-dev-android-arm64%5C%22%2C%5C%22versionDetection%5C%22%3Afalse%2C%5C%22sortMethodChoice%5C%22%3A%5C%22date%5C%22%7D%22%7D) खोलें।

### मैनुअल APK

वैकल्पिक रूप से, [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) से `shrimply-android-arm64.zip` (Tumbleweed) या `shrimply-dev-android-arm64.zip` (Dev) डाउनलोड करें, इसमें शामिल `.apk` को एक्सट्रैक्ट करें और इसे सीधे इंस्टॉल करें।

## फ़ाइलें और स्टोरेज

एक प्रति आयात करने के लिए सिस्टम दस्तावेज़ पिकर के माध्यम से मीडिया खोलें। सहेजे
गए प्रोजेक्ट और निर्यात किए गए रेंडर Android **Files** ऐप में दिखाई देते हैं।
