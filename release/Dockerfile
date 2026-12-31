FROM scratch
COPY rootfs/ /
WORKDIR /data
USER 65532:65532
ENTRYPOINT ["/app/bin/antigem-mock"]
CMD ["serve","--scenario","/app/examples/preview.yaml","--credentials","/data/access.json","--state","/data/sessions.db"]
