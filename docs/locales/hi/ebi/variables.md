# वेरिएबल

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

वृत्त को ज़ूम होते, आयत को घूमते और प्रोग्रेस मीटर को एक साथ अपडेट होते देखने के लिए लक्ष्य स्तर (target level) बदलें।

## बाइंडिंग और रिएक्टिविटी

Ebi में तीन बाइंडिंग रूप हैं:

- `let` किसी मान का वर्तमान समय का अपरिवर्तनीय (immutable) स्नैपशॉट कैप्चर करता है।
- `mut` एक म्यूटेबल इनपुट बनाता है जिसे आप पुनः असाइन कर सकते हैं या `animate(...)` से संचालित कर सकते हैं।
- `sig` अन्य इनपुट से व्युत्पन्न एक रिएक्टिव सिग्नल परिभाषित करता है जो उन इनपुट के बदलने पर अपने-आप अपडेट होता है।

मानक नाम सुरक्षित होते हैं, और किसी बाहरी बाइंडिंग को शैडो करना एक त्रुटि है।

एलिमेंट एट्रिब्यूट लाइव एक्सप्रेशन बनाए रखते हैं। जब आपको लाइव निर्भरता के बजाय स्नैपशॉट की आवश्यकता हो, तो `let saved = level` का उपयोग करें। सिग्नल एक्सप्रेशन शुद्ध (pure) होने चाहिए, और दो एनिमेशन एक ही समय में एक ही `mut` इनपुट पर नहीं लिख सकते।

फ़ंक्शन में लाइव सिग्नल पास करने और लौटाने के लिए, [सिग्नल पैरामीटर और रिटर्न](functions.md#signal-parameters-and-returns) देखें।
कीफ़्रेम्ड सिग्नल एनिमेशन के लिए, [कर्व](types/curves.md) देखें।

## रिफ़्लेक्टेड इनपुट

`reflect(default, key=..., label=...)` मॉड्यूल स्कोप पर एक टाइप्ड रनटाइम इनपुट उपलब्ध कराता है ताकि मानों को Shrimply के इंस्पेक्टर, ब्राउज़र प्लेग्राउंड, या [CLI](cli.md#reflected-input-overrides) में समायोजित किया जा सके:

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```

रिकॉर्ड को अपडेट होते देखने के लिए ऊपर शीर्षक, एक्सेंट रंग या ओपैसिटी बदलें। **Reset** डिफ़ॉल्ट मानों को पुनर्स्थापित करता है।

### सीमित संख्यात्मक और इकाई टाइप

`Percent<0%, 100%, 5%>` क्रमशः समावेशी न्यूनतम, समावेशी अधिकतम और इंस्पेक्टर कंट्रोल स्टेप घोषित करता है। तीनों आर्ग्यूमेंट आधार टाइप की इकाई का उपयोग करते हैं—उदाहरण के लिए, प्लेबैक गति के लिए `Number<0.25, 3, 0.05>` या देरी (delay) के लिए `Duration<0s, 2s, 50ms>`। सीमा के भीतर `53%` जैसा स्पष्ट मान तब भी वैध होता है, और Ebi डिफ़ॉल्ट तथा ओवरराइड दोनों पर सीमाओं की जाँच करता है।

इन्हें स्वतंत्र रूप से सेट करने के लिए किसी भी आर्ग्यूमेंट को नाम से दें। उदाहरण के लिए, `Length<step=1pt>` लंबाई को असीमित रखता है और इसके इंस्पेक्टर कंट्रोल को 1 pt का इंक्रीमेंट देता है। `Length<12pt, step=1pt>` न्यूनतम मान भी सेट करता है। छोड़ी गई सीमाएँ और इंक्रीमेंट आधार टाइप की सेटिंग्स का उपयोग करते हैं।

### रिफ़्लेक्शन नियम

- डिफ़ॉल्ट कुंजियाँ `relative/file.ebi::variable_name` होती हैं (साथ ही नेस्टेड फ़ील्ड पाथ जैसे `style.fill`)। वेरिएबल का नाम बदलने पर भी सहेजे गए ओवरराइड को स्थिर रखने के लिए एक स्पष्ट `key="..."` सेट करें; डुप्लिकेट कुंजियाँ विफल हो जाती हैं।
- `reflect` मॉड्यूल स्तर पर एक बार चलता है। `sig` की घोषणा में बराबर के चिह्न के दाईं ओर सिर्फ़ यही कॉल रखें। गणना के लिए अलग सिग्नल इस्तेमाल करें।

### क्लिप के बीच मान साझा करना

`let` के साथ `reflect` एक ऐसा स्थिर मान बनाता है जिसे आप बदल सकते हैं। `sig` के साथ स्रोत भी जोड़ सकते हैं। मान साझा करने के लिए मॉड्यूल स्तर की घोषणा से पहले `export` लिखें।

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

**Signals** में उसी सीक्वेंस से कोई संगत स्रोत चुनें। चक्र बनाने वाले कनेक्शन सूची में नहीं दिखते। **Local** से स्थानीय मान वापस मिलता है।
