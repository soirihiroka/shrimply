# प्रोजेक्ट सर्वर इंस्टॉलेशन

## Docker के साथ चलाएँ

क्रेडेंशियल के साथ `project-server.env` बनाएँ (यह खाता सर्वर पर सभी प्रोजेक्ट्स तक पहुँच रखता है):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

`project-server.env` के बगल में `compose.yaml` सहेजें और इसे `docker compose up -d` से प्रारंभ करें:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

यह लोकल उपयोग या रिवर्स प्रॉक्सी के लिए `127.0.0.1:27486` पर बाइंड होता है। DNS-SD डिस्कवरी के साथ सीधे LAN एक्सेस के लिए, `ports` को `network_mode: host` से बदलें और `SHRIMPLY_PROJECT_SERVER_NAME` सेट करें ताकि Docker कंटेनर ID की रिपोर्ट न करे।

## स्टोरेज

सर्वर `/data/projects.sqlite` (मेटाडेटा और एम्बेडेड टेक्स्ट) के साथ `/data/projects.sqlite.blobs/` (कंटेंट-एड्रेस्ड मीडिया, जो डेटाबेस पथ में `.blobs` जोड़कर बनता है) को संग्रहीत करता है।

नामित वॉल्यूम के बजाय होस्ट डायरेक्टरी को बाइंड-माउंट करने के लिए, उन्हें कंटेनर UID/GID `10001` द्वारा लिखने योग्य बनाएँ (उदा. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) और `/data` पर माउंट करें (और वैकल्पिक रूप से `/data/projects.sqlite.blobs` पर दूसरी डिस्क माउंट करें)। दोनों पथों का बैकअप लेने या उन्हें एक साथ स्थानांतरित करने से पहले सर्वर को रोक दें।

## कॉन्फ़िगरेशन

### एनवायरनमेंट वेरिएबल

| वेरिएबल | आवश्यक | डिफ़ॉल्ट | विवरण |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | हाँ | — | साइन-इन उपयोगकर्ता नाम (गैर-रिक्त, बिना `:`)। |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | हाँ | — | साइन-इन पासवर्ड (गैर-रिक्त)। |
| `SHRIMPLY_PROJECT_SERVER_NAME` | नहीं | होस्टनाम | `GET /v1`, कैटलॉग और LAN डिस्कवरी के लिए प्रदर्शन नाम (अधिकतम 80 वर्ण)। |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | नहीं | चालू (गैर-लूपबैक) | LAN DNS-SD (`_shrimply._tcp.local.`) को अक्षम करने के लिए `0` सेट करें। |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | नहीं | बंद | रिमोट रीस्टार्ट/अपग्रेड के लिए `packaging/project-server-maintenance.py` का Unix सॉकेट पथ। |
| `SHRIMPLY_BUILD_GIT_HASH` | नहीं | — | `GET /v1` और `--build-info` द्वारा रिपोर्ट किया गया 40-वर्ण का कमिट SHA (रिमोट रखरखाव के लिए आवश्यक)। |

### CLI आर्ग्युमेंट

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` का डिफ़ॉल्ट `0.0.0.0:27486` है।
- Docker में `DATABASE_PATH` का डिफ़ॉल्ट `/data/projects.sqlite` है।
- `--version` और `--build-info` वर्ज़न/प्रोटोकॉल मेटाडेटा प्रिंट करते हैं और बाहर निकल जाते हैं।

## Shrimply से कनेक्ट करें

1. **सेटिंग्स → सर्वर → प्रोजेक्ट सर्वर** में सर्वर URL (उदा. `http://127.0.0.1:27486`) जोड़ें और साइन इन करें (या `shrimply project login` का उपयोग करें)। केवल होस्टनाम देने पर पहले HTTPS का प्रयास किया जाता है, फिर पोर्ट `27486` पर HTTP का।
2. लॉन्चर से [साझा प्रोजेक्ट बनाएँ या खोलें](index.md#shared-projects)।

रिवर्स प्रॉक्सी के पीछे, HTTPS टर्मिनेट करें और `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` और `/shrimply.project.v4.ProjectService/*` को क्लियरटेक्स्ट HTTP/2 पर फ़ॉरवर्ड करें (किसी भी URL पथ उपसर्ग को हटाते हुए)।

## रिमोट रीस्टार्ट और अपग्रेड

Linux Docker Compose होस्ट पर, रखरखाव प्रबंधक चलाएँ:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

कंटेनर में `./project-server-maintenance:/maintenance` को बाइंड-माउंट करें (स्वयं सॉकेट फ़ाइल को नहीं), `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` सेट करें, और यदि रिवर्स प्रॉक्सी का उपयोग कर रहे हैं तो `/shrimply.project.maintenance.v1.ProjectMaintenance/*` फ़ॉरवर्ड करें।

| विकल्प | डिफ़ॉल्ट | विवरण |
| --- | --- | --- |
| `--compose-file` | आवश्यक | `compose.yaml` का पथ। |
| `--socket` | आवश्यक | Unix सॉकेट के लिए होस्ट पथ। |
| `--service` | `shrimply-project-server` | Compose सेवा का नाम। |
| `--server-uid` | `10001` | सॉकेट से कनेक्ट करने के लिए अनुमत होस्ट UID। |
| `--pull` | बंद | अपग्रेड के लिए हर 5 मिनट में रजिस्ट्री की जाँच करें (अन्यथा रीस्टार्ट के लिए हर 15 सेकंड में लोकल इमेज की जाँच करता है)। |
