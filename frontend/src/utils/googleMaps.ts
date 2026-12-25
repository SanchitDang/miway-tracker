interface Place {
  latitude: number;
  longitude: number;
}

export const placeUrl = ({ latitude, longitude }: Place) =>
  `https://www.google.com/maps/search/?api=1&query=${latitude},${longitude}`;

export const directionsUrl = ({ latitude, longitude }: Place) =>
  `https://www.google.com/maps/dir/?api=1&destination=${latitude},${longitude}`;
