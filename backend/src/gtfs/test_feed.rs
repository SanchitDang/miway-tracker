//! A tiny GTFS feed for tests. It copies the oddities of the real one: padded
//! numbers, rows out of order, a second route and no `calendar.txt`.

use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
};

use zip::{ZipWriter, write::SimpleFileOptions};

pub struct TestFeed(BTreeMap<&'static str, String>);

impl TestFeed {
    pub fn new() -> Self {
        Self(BTreeMap::new())
            .with(
                "routes.txt",
                "\u{feff}route_id,route_short_name,route_long_name\n\
                 1,1,Dundas\n\
                 90,90,\"Terragar-Copenhagen Loop\"\n",
            )
            .with(
                "trips.txt",
                "route_id,service_id,trip_id,trip_headsign,block_id,shape_id\n\
                 90,wk,t1,90 W Terragar To Meadowvale,b1,s1\n\
                 90,wk,c1,90 E Copenhagen To Meadowvale,,missing\n\
                 1,sat,x1,1 E Dundas,b9,s9\n",
            )
            .with(
                "stop_times.txt",
                "trip_id,arrival_time,departure_time,stop_id,stop_sequence,pickup_type\n\
                 t1,07:20:00,07:20:00,6002,10,1\n\
                 t1,07:00:00,07:00:00,2244,1,0\n\
                 t1,07:10:00,07:10:00,4531,2,\n\
                 x1,08:00:00,08:00:00,0001,1,0\n\
                 c1,07:20:00,07:22:00,2244,1,0\n\
                 c1,07:30:00,07:30:00,2274,2,0\n\
                 c1,07:40:00,07:40:00,6002,3,1\n",
            )
            .with(
                "stops.txt",
                "stop_id,stop_name,stop_lat,stop_lon\n\
                 6002,\"Drop Off\",  43.583791, -79.759020\n\
                 2244,\"Platform B\",  43.583618, -79.759036\n\
                 4531,\"Rosehurst\",  43.58, -79.78\n\
                 2274,\"Copenhagen\",  43.59, -79.76\n\
                 place_x,\"Station\",,\n\
                 0001,\"Other\",  43.5, -79.6\n",
            )
            .with(
                "shapes.txt",
                "shape_id,shape_pt_lat,shape_pt_lon,shape_pt_sequence\n\
                 s1,43.2,-79.2,10002\ns1,43.1,-79.1,10001\ns9,1,1,1\n",
            )
            .with(
                "calendar_dates.txt",
                "service_id,date,exception_type\n\
                 wk,20261228,1\nwk,20261224,1\nsat,20270102,1\n",
            )
    }

    pub fn with(mut self, file: &'static str, content: &str) -> Self {
        self.0.insert(file, content.to_owned());
        self
    }

    pub fn without(mut self, file: &str) -> Self {
        self.0.remove(file);
        self
    }

    pub fn zip(&self) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (file, content) in &self.0 {
            zip.start_file(*file, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
}
