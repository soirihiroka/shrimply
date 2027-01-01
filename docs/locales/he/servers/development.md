# פיתוח שרתים

הריצו או בדקו כל אחד מהשרתים משורש המאגר באמצעות `Makefile`, או בנו תמונות
מכולה מקומיות בעזרת Docker.

## שרת פרויקטים

### הרצה מקוד מקור

ייצאו את [פרטי ההתחברות לשרת](project-server.md#run-with-docker-compose) במעטפת
שלכם והריצו:

```console
$ make dev-project-server
$ make project-server-check
```

`make dev-project-server` מאזין ב-`127.0.0.1:27486` (כאשר גילוי LAN מושבת על
loopback) וכותב נתונים אל `target/project-server-dev.sqlite` ואל
`target/project-server-dev.sqlite.blobs/`.

### בניית תמונת Docker

לשרת הפרויקטים יש סביבת עבודה (workspace) וקובץ נעילה משלו של Cargo תחת
`project-server/`. בנו משורש המאגר:

```console
$ docker buildx build --load -f project-server/Dockerfile \
    --build-arg SHRIMPLY_BUILD_GIT_HASH="$(git rev-parse HEAD)" \
    -t shrimply-project:local .
```

העברת `SHRIMPLY_BUILD_GIT_HASH` מאכלסת את `--build-info` ואת `GET /v1` כך ש
[תחזוקה מרחוק](project-server.md#remote-restart-and-upgrade) תוכל לאמת גרסאות
מוכנות.

## שרת חישוב

### הרצה מקוד מקור

דורש Python 3.14 ו-`uv`. משורש המאגר:

```console
$ make dev-compute-server
$ make compute-server-check
```

### בניית תמונת Docker

```console
$ docker build --build-context shrimply=. -t shrimply-compute:local compute-server
```

העבירו `--build-arg CUDA_VERSION=13.0` עבור גרסת CUDA 13.0.
