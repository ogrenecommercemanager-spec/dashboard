FROM python:3.13-slim
WORKDIR /app
COPY probe.py ./
USER 65532:65532
ENV PYTHONUNBUFFERED=1
EXPOSE 8080
CMD ["python", "probe.py"]
