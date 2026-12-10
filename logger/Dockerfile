# Bedussi data logger: standard-library Python, no packages.
FROM python:3.12-alpine
RUN apk add --no-cache tzdata
COPY bedussi_logger.py /app/bedussi_logger.py
USER 1000:1000
ENV PYTHONUNBUFFERED=1 BEDUSSI_STATE=/state BEDUSSI_DATA=/data
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=5s --start-period=60s \
  CMD python3 -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8080/health', timeout=4)"
ENTRYPOINT ["python3", "-u", "/app/bedussi_logger.py"]
