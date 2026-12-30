FROM rust:1-bookworm
RUN ln -s "$(rustc --print sysroot)" /opt/stable
ENV PATH="/opt/stable/bin:${PATH}"
COPY sting /usr/local/bin/sting
RUN chmod 755 /usr/local/bin/sting
USER 65534:65534
WORKDIR /work
