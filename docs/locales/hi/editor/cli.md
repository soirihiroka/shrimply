# CLI

डेस्कटॉप पर, अपने `PATH` में `shrimply` और `ebi` जोड़ने के लिए **सेटिंग्स → एकीकरण → कमांड लाइन** के अंतर्गत **इंस्टॉल करें** चुनें (इसके बाद अपना टर्मिनल दोबारा खोलें)। `ebi` लिंक उसी एक्ज़ीक्यूटेबल के माध्यम से [Ebi CLI](../ebi/cli.md) चलाता है।

## कमांड खोजें

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

प्रोजेक्ट चुनने के लिए `--project PATH` और समर्थित संपादनों का प्रीव्यू देखने के लिए `--dry-run` का उपयोग करें।

## प्रोजेक्ट और सक्रिय सत्र

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

दोनों कमांड एक `target` लौटाते हैं जिसे आप `--project` को पास कर सकते हैं या `SHRIMPLY_PROJECT` के माध्यम से सेट कर सकते हैं (एक लोकल `.shrimp` पथ या `SERVER_URL#PROJECT_UUID`)। क्लिप लक्ष्य को बार-बार दोहराने से बचने के लिए `clips list` से प्राप्त क्लिप UUID को `SHRIMPLY_CLIP` पर सेट करें। स्पष्ट फ़्लैग एनवायरनमेंट डिफ़ॉल्ट को ओवरराइड करते हैं।

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## प्रोजेक्ट रेंडर करें

एडिटर खोले बिना `.shrimp` प्रोजेक्ट रेंडर करें (यदि कोई सक्रिय सत्र मौजूद है, तो रेंडरिंग उसके वर्तमान स्नैपशॉट का उपयोग करती है):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

पहले एडिटर में [बाहरी टाइमलाइन](interchange.md) आयात करें और उन्हें `.shrimp` के रूप में सहेजें। Blender और Manim स्रोत पहले से **सेटिंग्स → विश्वसनीय स्रोत** में अनुमोदित होने चाहिए।

## प्लेबैक बेंचमार्क करें

- `shrimply player performance --project project.shrimp` किसी खुले एडिटर सत्र से रोलिंग औसत/P95/P99 टाइमिंग (नैनोसेकंड में) पढ़ता है।
- `shrimply player benchmark --project project.shrimp --frames 120` नेटिव प्रीव्यू वर्कर पर हेडलेस कोल्ड और वॉर्म पास चलाता है तथा थ्रूपुट, लेटेंसी और प्रति-चरण प्रोफ़ाइलिंग की रिपोर्ट करता है।
