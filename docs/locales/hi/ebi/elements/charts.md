# चार्ट्स

ग्राफ़ के लिए `Axes()` या ग्रिड के लिए `NumberPlane()` से शुरुआत करें। वही निर्देशांक
कर्व, मार्कर, गाइड और लेबल का स्थान तय करते हैं। ये विज़ुअल Ebi एलिमेंट्स हैं जिन्हें आप
कहीं भी रख सकते हैं और एनिमेट कर सकते हैं।

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

कर्व और मार्कर को एक साथ चलते देखने के लिए **Amplitude** बदलें। दोनों अपने निर्देशांक
उसी एक सिग्नल से प्राप्त करते हैं। `Plot` को हिलाने से उसके अक्ष और सभी चाइल्ड एलिमेंट्स
एक साथ हिलते हैं। प्रत्येक सीरीज़ को एक स्वतंत्र एलिमेंट के रूप में भी माउंट और एनिमेट
किया जा सकता है। जब तक आप अलग `x_range` न दें, प्लॉट x-अक्ष की रेंज का ही उपयोग करता है।
अक्षों के लिए, रेंज का तीसरा मान टिक स्टेप होता है। किसी प्लॉट की सैंपलिंग रेंज में यह
सैंपलिंग स्टेप को नियंत्रित करता है। `320pt` जैसी Ebi लंबाइयाँ `x_length` और `y_length`
सेट करती हैं।

## चार्ट गाइड्स

- <span id="plot-functions-data-and-annotations"></span>[फ़ंक्शन और डेटा](charts/functions-and-data.md) में अक्ष, कर्व, बिंदु और एनोटेशन शामिल हैं।
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[डिस्ट्रीब्यूशन](charts/distributions.md) में हिस्टोग्राम, डेंसिटी एस्टिमेट और सांख्यिकीय प्लॉट शामिल हैं।
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D प्लॉट्स](charts/3d-plots.md) में 3D प्रक्षेपवक्र (ट्रैजेक्टरी), सतहें, फ़्लो फ़ील्ड और वेक्टर फ़ील्ड शामिल हैं।
