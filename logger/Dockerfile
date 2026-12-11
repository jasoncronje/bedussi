# Bedussi data logger: standard-library Python, no packages.
# Build context: the repo root (logger/compose.yaml, logger/deploy.sh).
FROM python:3.12-alpine
RUN apk add --no-cache tzdata
# REVISION (the deployed commit) exists only in deploy.sh's build folder.
COPY logger/run.py logger/bedussi_logger.py logger/webserver.py logger/dashboard.py logger/hubadmin.py REVISION* /app/
COPY logger/web /app/web
# The Expo web export (deploy.sh builds it into logger/webapp/; in git it holds
# only .keep). Served at / when it has index.html and BEDUSSI_WEB_ROOT is empty.
COPY logger/webapp /app/webapp
COPY tools/eightsleep/pull.py /app/eightsleep_pull.py
USER 1000:1000
ENV PYTHONUNBUFFERED=1 BEDUSSI_STATE=/state BEDUSSI_DATA=/data
# 8080: the web server (dashboard, web app, /v1 pass-through, /health passed
# through). 8079: the recorder's own /health, which the healthcheck asks
# directly, so the container's health is the recording's alone.
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=5s --start-period=60s \
  CMD python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8079/health', timeout=4)"
# Two processes: the recorder and the web server (run.py restarts the latter).
ENTRYPOINT ["python3", "-u", "/app/run.py"]
