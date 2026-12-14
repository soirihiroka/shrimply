# פיתוח שרת הפרויקטים

## הרצה מקוד מקור

ייצאו את [פרטי ההתחברות של השרת](install.md#run-with-docker) במעטפת שלכם והריצו
פקודה זו משורש המאגר.

```console
$ make dev-project-server
```

השרת מאזין בכתובת `127.0.0.1:27486` (כאשר גילוי LAN מושבת ב-loopback)
ושומר נתונים ב-`target/project-server-dev.sqlite` וב-`target/project-server-dev.sqlite.blobs/`.
השתמשו באמצעי אחסון חדש עבור פרויקטים של פרוטוקול 6. הריצו `make project-server-check` כדי לבדוק את קוד ה-Rust של השרת.

## בניית תמונת Docker

בנו את הקונטיינר משורש המאגר. לשרת יש סביבת עבודה (workspace) וקובץ נעילה של Cargo
משלו תחת `project-server/`.

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

העברת `SHRIMPLY_BUILD_GIT_HASH` מאכלסת את `--build-info` ואת `GET /v1` כך
שתחזוקה מרחוק תוכל לאמת את הבנייה המוכנה. השתמשו ב-`shrimply-project:local`
כתמונה ב[קובץ ה-Compose או בפקודת ה-Docker](install.md#run-with-docker) שלכם.
