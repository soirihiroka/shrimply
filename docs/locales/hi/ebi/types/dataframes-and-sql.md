# DataFrame और SQL

Ebi आपको रिकॉर्ड की टाइप की गई लिस्ट को या तो `DataFrame` स्तंभ संचालन या `query<T>`
के माध्यम से एम्बेडेड SQL से रूपांतरित करने देता है। दोनों
[चार्ट](../elements/charts.md) के लिए तैयार टाइप किया गया डेटा उत्पन्न करते हैं।

## DataFrame

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

कटऑफ़ समायोजित करने के लिए **न्यूनतम फ़्रेम** (Minimum Frames) बदलें। जब आपको
पंक्तियाँ या कोई स्तंभ वापस टाइप की गई `List` के रूप में चाहिए, तो `.to_list()` कॉल
करें।

### पंक्ति और स्तंभ संचालन

| संचालन | उद्देश्य |
| --- | --- |
| `df["value"]` | एक टाइप किया गया स्तंभ (`Series`) निकालें। |
| `df.select(["x", "y"])` | केवल निर्दिष्ट स्तंभ रखें। |
| `df[df["value"] > 0]` | `df` से बने बूलियन मास्क से पंक्तियों को फ़िल्टर करें। |
| `df.assign(ratio=df["x"] / df["y"])` | कोई स्तंभ जोड़ें या बदलें। |
| `df.sort_values("value", ascending=false)` | पंक्तियों को सॉर्ट करें। |
| `df.head(5)`, `df.tail(5)` | पहली या अंतिम पंक्तियाँ लें। |
| `df.groupby("category").agg({value="sum"})` | प्रति समूह पंक्तियों को समेकित (aggregate) करें। |
| `df.merge(other, on="id", how="left")` | कुंजी स्तंभ पर फ़्रेमों को जोड़ें (join)। |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | किसी स्तंभ का सारांश निकालें। |
| `df["value"].isna()`, `.fillna(0)` | अनुपस्थित मानों का पता लगाएँ या उन्हें बदलें। |
| `df.dropna(subset=["value"])` | चुने हुए स्तंभों में अनुपस्थित मान वाली पंक्तियाँ हटाएँ। |

प्रत्येक संचालन एक नया अपरिवर्तनीय (immutable) `DataFrame` लौटाता है। स्तंभों के नाम
लिटरल होने चाहिए, और बूलियन मास्क उसी फ़्रेम से बने होने चाहिए जिसे फ़िल्टर किया जा
रहा है।

## SQL क्वेरी

एक या अधिक टाइप की गई रिकॉर्ड लिस्ट पर SQL चलाने और जाँची गई `List<T>` प्राप्त करने
के लिए `query<T>` का उपयोग करें:

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

परिणाम पंक्तियों को फ़िल्टर करने के लिए **न्यूनतम शब्द** (Minimum Words) बदलें।
पैरामीटर को सुरक्षित रूप से बाइंड करने के लिए SQL स्ट्रिंग के भीतर `{value}` का उपयोग
करें, या किसी डायनेमिक आइडेंटिफ़ायर को उद्धृत (quote) करने के लिए `SqlIdent(name)` का
उपयोग करें। `query<Caption>` यह सत्यापित करता है कि लौटाए गए स्तंभ `Caption` से मेल
खाते हैं। शून्य-स्वीकार्य (nullable) स्तंभों के लिए `Option<T>` का उपयोग करें और जब
भी पंक्तियों का क्रम महत्वपूर्ण हो तो `ORDER BY` का उपयोग करें।
