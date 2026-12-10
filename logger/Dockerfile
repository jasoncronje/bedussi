# Bedussi data logger: standard-library Python, no packages.
# Build context: the repo root (logger/compose.yaml, logger/deploy.sh).
FROM python:3.12-alpine
RUN apk add --no-cache tzdata
# REVISION (the deployed commit) exists only in deploy.sh's build folder.
COPY logger/bedussi_logger.py logger/dashboard.py logger/hubadmin.py REVISION* /app/
COPY logger/web /app/web
COPY tools/eightsleep/pull.py /app/eightsleep_pull.py
USER 1000:1000
ENV PYTHONUNBUFFERED=1 BEDUSSI_STATE=/state BEDUSSI_DATA=/data
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=5s --start-period=60s \
  CMD python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8080/health', timeout=4)"
ENTRYPOINT ["python3", "-u", "/app/bedussi_logger.py"]
