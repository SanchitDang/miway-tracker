import { directionsUrl, placeUrl } from '../utils/googleMaps';

interface Props {
  place: { latitude: number; longitude: number };
}

export function MapLinks({ place }: Props) {
  return (
    <div className="map-links">
      <a className="button primary" href={directionsUrl(place)} target="_blank" rel="noreferrer">
        Get directions
      </a>
      <a className="button" href={placeUrl(place)} target="_blank" rel="noreferrer">
        Open in Google Maps
      </a>
    </div>
  );
}
