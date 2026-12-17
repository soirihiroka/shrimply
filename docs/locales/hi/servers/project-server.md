# प्रोजेक्ट सर्वर

स्थानीय या रिमोट मशीन पर साझा Shrimply प्रोजेक्ट, रिवीज़न इतिहास, सिंक मीडिया और
लाइव कैप्चर सेशन होस्ट करें (डिफ़ॉल्ट पोर्ट `27486`)।

## Docker Compose के साथ चलाएँ

क्रेडेंशियल के साथ `project-server.env` बनाएँ (यह खाता सर्वर के सभी प्रोजेक्ट
एक्सेस करता है):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` के पास `compose.yaml` सहेजें और `docker compose up -d` से
कंटेनर शुरू करें:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

यह स्थानीय एक्सेस या रिवर्स प्रॉक्सी के लिए `127.0.0.1:27486` से बाइंड होता है।
स्वचालित DNS-SD डिस्कवरी के साथ सीधे LAN एक्सेस के लिए, `ports` को
`network_mode: host` से बदलें और `SHRIMPLY_PROJECT_SERVER_NAME` सेट करें ताकि
Docker कंटेनर ID का विज्ञापन न करे।

## Shrimply को कनेक्ट करें

1. **सेटिंग्स → सर्वर → प्रोजेक्ट सर्वर** खोलें, सर्वर URL (जैसे
   `http://127.0.0.1:27486`) जोड़ें और साइन इन करें, या [CLI](../editor/cli.md)
   से `shrimply project login` चलाएँ। केवल होस्टनाम देने पर पहले HTTPS और फिर
   पोर्ट `27486` पर HTTP आज़माया जाता है।
2. नया प्रोजेक्ट बनाते समय **स्थान** के अंतर्गत सर्वर चुनें, या लॉन्चर से मौजूदा
   साझा प्रोजेक्ट खोलें।

रिवर्स प्रॉक्सी के पीछे HTTPS टर्मिनेट करें और किसी भी URL पाथ प्रीफ़िक्स को
हटाते हुए `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*`, तथा
`/shrimply.project.v4.ProjectService/*` को क्लियरटेक्स्ट HTTP/2 पर फ़ॉरवर्ड करें।

## साझा प्रोजेक्ट और वर्ज़न इतिहास

सहयोगी अपने स्वतंत्र प्लेहेड और चयन बनाए रखते हैं। गैर-ओवरलैपिंग संपादन
स्वचालित रूप से नवीनतम रिवीज़न में मर्ज हो जाते हैं; सक्रिय संपादन के लिए सर्वर
कनेक्शन आवश्यक है।

- एक स्टैंडअलोन `.shrimp` फ़ाइल और उसके साथ वाला `.media` फ़ोल्डर एक्सपोर्ट
  करने के लिए **इस रूप में सहेजें** का उपयोग करें (दोनों को साथ ले जाएँ)।
- [Blender](../editor/integrations/blender.md) और
  [Manim](../editor/integrations/manim.md) दृश्यों को साझा प्रोजेक्ट में जोड़ने
  से पहले मीडिया फ़ाइलों में रेंडर करें।
- **सेटिंग्स → कैश → साफ़ करें** सर्वर स्टोरेज को प्रभावित किए बिना स्थानीय रूप
  से डाउनलोड मीडिया और पिन किए गए रिमोट Ebi एसेट हटाता है।

### CLI वर्ज़न इतिहास

Shrimply और प्रोजेक्ट सर्वर को एक साथ अपग्रेड करें। CLI में साझा प्रोजेक्ट को
`SERVER_URL#PROJECT_UUID` से संबोधित करें:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

पुनर्स्थापित रिवीज़न को नए हेड के रूप में प्रकाशित करने के लिए `--dry-run` हटाएँ
(यदि इस बीच नए संपादन आ गए हों तो `--expected-head` प्रक्रिया रद्द कर देता है)।

### एम्बेडेड प्रोजेक्ट टेक्स्ट फ़ाइलें

प्रोजेक्ट केस-सेंसिटिव पाथ के अंतर्गत स्क्रिप्ट और टेक्स्ट डेटा एम्बेड कर सकते हैं:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

एम्बेडेड Ebi स्क्रिप्ट प्रोजेक्ट फ़ाइल ट्री के भीतर सापेक्ष इम्पोर्ट हल करती हैं,
और साझा Ebi स्क्रिप्ट द्वारा प्राप्त रिमोट HTTP एसेट सभी सहयोगियों के लिए सर्वर
पर पिन हो जाते हैं।

## स्टोरेज, कॉन्फ़िगरेशन और अपग्रेड

कंटेनर `/data/projects.sqlite` को `/data/projects.sqlite.blobs/` के साथ संग्रहीत
करता है। नामित वॉल्यूम के बजाय होस्ट डायरेक्टरी को बाइंड-माउंट करने के लिए उन्हें
UID/GID `10001` द्वारा लिखने योग्य बनाएँ (उदाहरण के लिए,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) और `/data` पर माउंट
करें। दोनों पाथ को एक साथ बैकअप लेने या स्थानांतरित करने से पहले सर्वर बंद करें।

### एनवायरनमेंट वेरिएबल और CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` का डिफ़ॉल्ट `0.0.0.0:27486` है; Docker में `DATABASE_PATH` का
डिफ़ॉल्ट `/data/projects.sqlite` है (`--version` और `--build-info` वर्ज़न
मेटाडेटा प्रिंट करके बाहर निकल जाते हैं)।

| वेरिएबल | आवश्यक | डिफ़ॉल्ट | विवरण |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | हाँ | कोई नहीं | साइन-इन यूज़रनेम (गैर-रिक्त, `:` रहित)। |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | हाँ | कोई नहीं | साइन-इन पासवर्ड (गैर-रिक्त)। |
| `SHRIMPLY_PROJECT_SERVER_NAME` | नहीं | होस्टनाम | कैटलॉग और LAN डिस्कवरी के लिए प्रदर्शन नाम (अधिकतम 80 वर्ण)। |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | नहीं | चालू (नॉन-लूपबैक) | LAN DNS-SD (`_shrimply._tcp.local.`) अक्षम करने के लिए `0` सेट करें। |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | नहीं | बंद | रिमोट रीस्टार्ट/अपग्रेड के लिए `packaging/project-server-maintenance.py` से Unix सॉकेट पाथ। |
| `SHRIMPLY_BUILD_GIT_HASH` | नहीं | कोई नहीं | रिमोट मेंटेनेंस सत्यापन के लिए आवश्यक 40-वर्ण कमिट SHA। |

### रिमोट रीस्टार्ट और अपग्रेड

Linux Docker Compose होस्ट पर Compose के साथ मेंटेनेंस मैनेजर चलाएँ:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

कंटेनर में `./project-server-maintenance:/maintenance` को बाइंड-माउंट करें (स्वयं
सॉकेट फ़ाइल नहीं, बल्कि डायरेक्टरी माउंट करें),
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` सेट करें,
और रिवर्स प्रॉक्सी उपयोग करने पर `/shrimply.project.maintenance.v1.ProjectMaintenance/*`
फ़ॉरवर्ड करें।

| विकल्प | डिफ़ॉल्ट | विवरण |
| --- | --- | --- |
| `--compose-file` | आवश्यक | `compose.yaml` का पाथ। |
| `--socket` | आवश्यक | Unix सॉकेट के लिए होस्ट पाथ। |
| `--service` | `shrimply-project-server` | Compose सेवा का नाम। |
| `--server-uid` | `10001` | सॉकेट से कनेक्ट होने की अनुमति वाला होस्ट UID। |
| `--pull` | बंद | अपग्रेड के लिए हर 5 मिनट में रजिस्ट्री की जाँच करता है (अन्यथा रीस्टार्ट के लिए हर 15 सेकंड में स्थानीय इमेज जाँचता है)। |
