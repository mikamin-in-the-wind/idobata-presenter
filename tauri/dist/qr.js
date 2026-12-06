const qr = document.getElementById('qr');
const qrImage = document.getElementById('image');
const message = document.getElementById('message');
const missingKey = message.textContent;

window.renderQr = ({ size, image, error }) => {
  document.body.dataset.size = size;
  if (image) {
    qrImage.src = image;
  } else {
    qrImage.removeAttribute('src');
  }
  qr.hidden = !image;
  message.hidden = Boolean(image);
  message.textContent = error ? 'QRコードを作れませんでした' : missingKey;
};
