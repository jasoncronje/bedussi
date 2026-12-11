FROM eclipse-temurin:21-jdk-jammy AS java
FROM node:24-bookworm
COPY --from=java /opt/java/openjdk /opt/java/openjdk
ENV JAVA_HOME=/opt/java/openjdk ANDROID_HOME=/opt/android
ENV PATH=${JAVA_HOME}/bin:${ANDROID_HOME}/cmdline-tools/latest/bin:${ANDROID_HOME}/build-tools/37.0.0:${PATH}
RUN curl -fsSL --retry 3 https://dl.google.com/android/repository/commandlinetools-linux-17093898_latest.zip -o /tmp/tools.zip \
    && echo '004febf4fc1c08a429c3a8bb9811ce5b48c69652  /tmp/tools.zip' | sha1sum -c - \
    && mkdir -p "$ANDROID_HOME/cmdline-tools" \
    && unzip -q /tmp/tools.zip -d /tmp \
    && mv /tmp/cmdline-tools "$ANDROID_HOME/cmdline-tools/latest" \
    && rm /tmp/tools.zip
RUN yes | sdkmanager --licenses >/dev/null \
    && sdkmanager --install 'platforms;android-37.0' 'build-tools;37.0.0' \
       'ndk;27.1.12297006' 'cmake;3.30.5' 'platform-tools' >/dev/null \
    && chown -R node:node "$ANDROID_HOME"
USER node
# Some native dependencies use the Android Gradle plugin's default tools.
RUN sdkmanager --install 'build-tools;36.0.0' 'cmake;3.22.1' >/dev/null
# Gradle launches Ninja directly. Its default pool counts all host CPUs.
RUN set -e; for ninja in "$ANDROID_HOME"/cmake/*/bin/ninja; do \
      mv "$ninja" "$ninja.real"; \
      printf '%s\n' '#!/bin/sh' 'exec "$0.real" -j2 "$@"' > "$ninja"; \
      chmod +x "$ninja"; \
    done
