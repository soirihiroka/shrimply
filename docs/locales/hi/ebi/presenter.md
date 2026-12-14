# Ebi Presenter

`ebi-presenter deck.ebi` के साथ सीधे एक सीमित 2D स्लाइड डेक खोलें।

* खुलते ही प्लेबैक शुरू हो जाता है और पहले `page()` स्टॉप पर रुक जाता है।
* <kbd>Right</kbd>, <kbd>Page Down</kbd>, या <kbd>Space</kbd> अगले स्टॉप पर ले जाता है।
* <kbd>Left</kbd> या <kbd>Page Up</kbd> पिछले स्टॉप पर वापस ले जाता है (या ट्रांज़िशन के
  दौरान अंतिम पहुँचे गए स्टॉप पर लौटता है)।
* <kbd>F11</kbd> फ़ुलस्क्रीन टॉगल करता है; <kbd>Escape</kbd> फ़ुलस्क्रीन से बाहर निकलता है।

बाहरी एनीमेशन सीक्वेंस में जहाँ भी प्लेबैक रोकना हो, वहाँ `page()` रखें। अंतिम
`page()` के बाद किसी भी एनीमेशन के अंत में भी प्रेज़ेंटर रुक जाता है। सामान्य Ebi
रेंडरिंग `page()` को शून्य अवधि मानती है। समयबद्ध ठहराव के लिए `wait(duration)` का
उपयोग करें। लेयर पृष्ठों के पार बनी रहती हैं, इसलिए आगे बढ़ते समय पहले के एलिमेंट
को छिपाएँ या एनीमेट करके हटाएँ।

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## रिलीज़ आर्काइव

`ebi-presenter-v` से शुरू होने वाले टैग GitHub Releases पर रिलीज़ आर्काइव प्रकाशित
करते हैं:

* **Linux (x86_64)** Vulkan और Wayland या X11 के साथ Ubuntu 26.04 को लक्षित करता है।
* **macOS (Apple Silicon)**: इसमें `lib/` में नेटिव लाइब्रेरी शामिल हैं; उस
  डायरेक्टरी को निष्पादन योग्य फ़ाइल के साथ रखें।
