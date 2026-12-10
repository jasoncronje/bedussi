# Bedussi data logger: standard-library Python, no packages.
FROM python:3.12-alpine
RUN apk add --no-cache tzdata
COPY bedussi_logger.py /app/bedussi_logger.py
USER 1000:1000
ENV PYTHONUNBUFFERED=1 BEDUSSI_STATE=/state BEDUSSI_DATA=/data
HEALTHCHECK --interval=60s --timeout=5s --start-period=60s \
  CMD python3 -c "import json,time,sys; s=json.load(open('/data/status.json')); sys.exit(time.time()-s['savedAt']>120)"
ENTRYPOINT ["python3", "-u", "/app/bedussi_logger.py"]
