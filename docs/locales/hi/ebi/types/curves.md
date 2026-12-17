# वक्र

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```


## कीफ़्रेम किए गए मान

`Curve<T>` समय को किसी संख्यात्मक स्केलर या निश्चित-आकार की संख्यात्मक List पर मैप
करता है।

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` सटीक टाइमस्टैम्प का उपयोग करता है; `at` सामान्यीकृत प्रगति (0..1) का उपयोग
करता है। कीफ़्रेम अंतराल के बाहर के मान निकटतम अंतिम बिंदु को बनाए रखते हैं। ऋणात्मक
समय विफल हो जाता है।

`animate` या तो अवधि के साथ `to=` लेता है या `curve=`। वक्र के साथ, डिफ़ॉल्ट अवधि
उसके अंतिम टाइमस्टैम्प के बराबर होती है; स्पष्ट अवधि देने पर उसका समय पुनः समायोजित
(retime) हो जाता है। `ease` को `curve` के साथ संयोजित नहीं किया जा सकता।

## कीफ़्रेम तर्क

`Keyframe(time: Duration, value: T, ...)` एक रिकॉर्ड लौटाता है जिसका उपयोग
`Curve(keys=[...])` में किया जाता है। सभी कीफ़्रेम की इकाइयाँ और List की लंबाई समान
होनी चाहिए।

| तर्क | प्रकार / डिफ़ॉल्ट | अर्थ |
| --- | --- | --- |
| `time` | `Duration`; आवश्यक | टाइमस्टैम्प; पहला कीफ़्रेम शून्य होता है और बाद के समय सख्ती से बढ़ते हैं। |
| `value` | संख्यात्मक स्केलर या निश्चित-आकार की संख्यात्मक List; आवश्यक | इस कीफ़्रेम पर मान। |
| `interpolation` | `"bezier"` (डिफ़ॉल्ट), `"linear"`, `"hold"` | यह कीफ़्रेम अगले कीफ़्रेम से कैसे जुड़ता है। |
| `tangents` | `"auto_clamped"` (डिफ़ॉल्ट), `"auto"`, `"manual"` | ओवरशूट सीमा के साथ/बिना स्वचालित हैंडल, या मैन्युअल हैंडल। |
| `handle_in` / `handle_out` | वैकल्पिक `{time: Duration, value: T}` | इस कीफ़्रेम से ऑफ़सेट; इनकमिंग समय गैर-धनात्मक और आउटगोइंग समय गैर-ऋणात्मक होता है। |

Shrimply में कीफ़्रेम संपादित करने के लिए कुंजी `List` को रिफ़्लेक्ट (`reflect`) करें। प्रत्येक खंड के भीतर टैंजेंट हैंडल क्रमबद्ध रहने चाहिए।

## ज्यामितीय पथ

`Curve(points=[[0,0], [10,20], [30,20]])` बिना घड़ी (समय) के एक पथ परिभाषित करता है।
`at(progress)` पथ के साथ दूरी का सैंपल लेता है; `direction(progress)` उसकी स्पर्शरेखा
(tangent) लौटाता है। चलने की गति नियंत्रित करने के लिए स्केलर प्रगति मान को एनिमेट
करें। समय-आधारित `sample`, `duration` और `animate(curve=...)` के लिए कीफ़्रेम आवश्यक
हैं।

`move_to` के लक्ष्य के रूप में एक 2D पथ पास करें। इसके पहले और अंतिम बिंदु तत्व की
प्रारंभिक और अंतिम स्थिति निर्धारित करते हैं। प्रत्येक बिंदु पर दो `pt` निर्देशांक या
दो प्रतिशत का उपयोग करें, और पूरे पथ में एक ही इकाई रखें।

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

ज्यामितीय पथ डिफ़ॉल्ट रूप से रैखिक समय (linear timing) का उपयोग करते हैं और `ease=`
स्वीकार करते हैं। कीफ़्रेम किए गए पथ अपने टाइमस्टैम्प और ईज़िंग हैंडल का उपयोग करते
हैं। उनका समय पुनः समायोजित करने के लिए `duration=` सेट करें।
